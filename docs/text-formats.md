# The text asset formats — and what binary is left

**Status: surveyed and partly read.** Tools in `tools/ngltext.py`. The headline
is a scope finding rather than a format solve:

> **1,407 of the 12,761 ST2 entries are text, and after ST2, XBMESH and ANMX,
> only 68 entries in 4 formats remain genuinely unknown.**

Everything here was established from the shipped data plus the strings and
loader addresses in `kspsOLD.exe`. No leaked source was consulted.

---

## 1. Census

`python tools/ngltext.py census "<Game>/Data"` classifies every entry by the
fraction of bytes that are printable ASCII:

| Ext | Files | Verdict | What it is |
|---|---|---|---|
| `DDS` | 8,439 | binary | standard DirectDraw Surface |
| `ANMX` | 2,359 | binary | **solved** — `anmx-format.md` |
| `XBMESH` | 487 | binary | **solved** — `xbmesh-format.md` |
| `ENT` | 432 | plain text | entity definitions |
| `TXT` | 310 | text, non-ASCII codepage | localised UI strings |
| `IFL` | 298 | plain text | image file list (animated textures) |
| `BREAK` | 95 | plain text | wave break choreography |
| `TXTMESH` | 43 | plain text | the "obsolete multi-mesh format" |
| `PANEL` | 39 | **binary, unknown** | UI panels, magic `Pnl\0` |
| `BEACH` | 33 | plain text | per-beach wave table |
| `WAVE` | 27 | plain text | wave control grid |
| `SX` | 26 | plain text | compiled script object |
| `SCN` | 26 | plain text | scene: terrain + script + entities |
| `TER` | 26 | plain text | terrain: mesh ref + BSP tree |
| `ANIM` | 26 | **binary, unknown** | camera/scene animation, magic `Anm\0` |
| `ICON` | 26 | plain text | challenge and trick definitions |
| `CAM` | 25 | plain text | camera tuning curves |
| `ENX` | 24 | plain text | sound bank definitions |
| `FON` | 8 | plain text | font metrics |
| `DAT` | 8 | text, non-ASCII codepage | surfer bio data |
| `SNMX` | 2 | **binary, unknown** | scene animation, magic `SNMX` |
| `MAP` | 1 | **binary, unknown** | `FE_PATH.MAP`, frontend path |
| `TGA` | 1 | binary | standard Targa |

Thirteen extensions are **100% printable in every shipped file** — not "mostly
text", every byte of all 1,089 of them. `TXT` and `DAT` are text in a non-ASCII
codepage (the localised strings carry accented characters), which is why they
land at 98.98% and 99.71% rather than 100%.

**What is actually left to reverse engineer: `PANEL` (39), `ANIM` (26),
`SNMX` (2), `MAP` (1).** Sixty-eight entries.

## 2. Two text grammars

**Keyword + `chunkend`** — `ENT`, `TER`, `SCN`, `SX`, `TXTMESH`, `ENX`
(577 files). Whitespace-separated tokens, quoted strings for names, and
`chunkend` terminating a variable-length list:

```
"NEWENT"
node
  "SHOREBREAK"
  po
    1.000000 0.000000 0.000000 0.000000
    0.000000 1.000000 0.000000 0.000000
    0.000000 0.000000 1.000000 0.000000
  entity
    meshfile
      "Shorebreak000"
  chunkend
chunkend
```

**Line-oriented** — `BEACH`, `BREAK`, `WAVE`, `IFL`, `ICON`, `CAM`, `FON`
(512 files). One record per line, `//` or `;;` comments.

## 3. Formats that document themselves

Two of these ship with their own format reference in comments, which is better
evidence than anything static analysis could produce.

`.BEACH` is a three-line table under its own header:

```
//	Wave Score	.wave	.break		wavedata	scale	duration (sec)
wave	A		jaws	jaws		jaws		.95	.64	1000
wave	B		jaws	jaws_B		jaws		1	.74	1000
```

It also points at a `Beach Files.doc` that did not ship.

The table is not all a `.BEACH` holds. It may also carry `spawn` and
`billboard` commands in the same vocabulary as a `.BREAK`, and
`SEBASTIAN.BEACH` builds its entire pier that way — eleven
`spawn static_entity items\SEBASTIAN_PIER` lines placing `SEBASTIAN_PIER`,
`_EXTRA`, `_MIDDLE` and `_END` sections at descending z.

**That accounts for the last four unresolved `animid` values.** §7a reports
1,519 of 1,523 resolving to an animation node, with `PIER`, `PIER_END`,
`PIER_EXTRA` and `PIER_MIDDLE` left over. Those are exactly the suffixes of
the pier's runtime spawn names, so they are matched against a name built at
load time rather than against anything shipped — not missing data.

Seven stashes ship both `NAME.BEACH` and `NAME2.BEACH`. For Jaws the two name
the same grid at the same three scales and differ only in their `.BREAK`
scripts and durations, so the `2` is a second wave personality for one spot.

`.BREAK` carries a full command reference — roughly 40 lines of it — then the
data. Reproducing the essentials:

- `spawn <entity_type> <file_path> <file_name> <parameters>` where
  `entity_type` is `floating_entity` (bobs on the water), `static_entity`, or
  `surfing_entity` (has AI). Parameters include `position` (required), `scale`,
  `grindable`, `dummy`, `water`, `dont_rotate`, plus `marker`, `magnitude`,
  `time` and `smashable` as used in the shipped files.
- `event <event_type> time <t>`, with `tube_spit` and `photo` as the types.
- `billboard <file_path> <file_name> <parameters>` taking `time` and
  `position` (required) plus `velocity`, `scale`, `life`.
- `break <name> <time> <duration>` — the break events themselves, e.g.
  `break Tongue 25 .30`.

One comment is worth preserving verbatim: `dont_rotate: don't make the
billboard face the camera (long story, don't ask)`.

## 4. `.WAVE` — the wave you ride

This is the asset the game is about, and it is fully solved: the loader
`FUN_005bb1e0` parses it with `sscanf` against format strings still present in
the binary, and writes into a struct whose every byte is accounted for.

```
adf654ad, 2                                            magic, version
15, 15                                                 z samples, x samples
-46.189327, 0.004155, -24.271996, 4, 0, 128, 128, 128, 128
...                                                    one line per point
```

- first line, `"%x, %d
"` — a magic and a version. The magic is `0xadf654ad`
  in **all 27 files** and the loader reads it into a local and never looks at
  it again. The version is 2 everywhere.
- second line, `"%d, %d
"` — the inner and outer loop counts.
- each remaining line, `"%f, %f, %f, %d, %d, %d, %d, %d, %d
"` at version 2,
  or `"%f, %f, %f, %d, %d
"` below it, in which case the trailing four keep
  their default of 128.

If the first line does not yield two fields the loader defaults the grid to
16 x 11 and reads points from the very first line, with no header. Nothing
ships that way.

### The struct, and where the 16 x 16 ceiling comes from

The loader does not keep points together. Each field goes into its own
0x400-byte plane of 16 x 16 four-byte cells, indexed
`4 * x_index + 0x40 * z_index`:

| offset | contents |
| --- | --- |
| `0x0000` | 16 x 16 records of five floats (20 B): the four trailing values, then an unused slot |
| `0x1400` | x |
| `0x1800` | y |
| `0x1c00` | z |
| `0x2000` | the first trailing int — `region` |
| `0x2400` | the second — `marker` |
| `0x2800` | z sample count (the inner loop) |
| `0x2804` | x sample count (the outer loop) |

That totals `0x2808`, which is exactly the per-wave stride the loader uses to
index its slots, and exactly what its load-failure path zero-fills (`0xa02`
dwords). Nothing is left over, so there is no hidden field.

### Which axis is which

The inner loop strides 0x40 and the outer strides 4, so a file's lines arrive
in columns. The data confirms it: over all 27 files **x varies by at most
0.0298 within a run of consecutive lines** — by exactly 0 in 14 of them —
while z varies by 33 to 158 over the same run. Grouping the other way inverts
and ruins both figures.

So **z runs offshore to onshore**, the direction of travel, and **x runs along
the crest**. Neither axis is evenly spaced; both concentrate samples in the
middle where the wave pitches. `JAWS.WAVE` steps 10 units between its
outermost z samples and 0.6 through the lip.

The heights bear that out. Jaws has a trough at y = -3.19 immediately offshore
of a crest at y = +5.53, tapering toward both ends of the grid — a wave peaking
over a reef. `OPEN SEA.WAVE` is the control case: its y spread is **0.00 on
every axis**, a flat grid, which is right for the level with no wave.

### What the loader does to the data

Two things that matter for fidelity:

1. It multiplies every y by a per-slot scale, which is the `scale` column of
   the `.BEACH`. Jaws ships three waves off one grid at 0.95, 1.0 and 1.05.
2. It records `max(y) - min(y)` over the scaled grid. That is the wave's
   height, and the binary carries a `wave_height_meter` readout for it. For
   Jaws at scale 1.0 it is **8.724192**.

### Still unattributed

`region` (the first trailing int) takes every value from 0 to 14 and forms
contiguous, roughly rectangular patches over the grid — a segmentation of the
surface, with 4 along the whole offshore edge and 0 over the flat water
behind. It is authored per beach: 24 distinct files hold **18 distinct region
planes**, shared only between variants of one break (`BELLS`/`BELLSNIGHT`, the
three Teahupoo entries, and four beaches that reused one template). Its
consumer is not yet identified.

`marker` is **solved**, by `FUN_005bc3e0`. It opens by walking the marker
plane at `+0x2400` in exactly the order this format implies — outer over x at
stride 4, inner over z at stride 0x40 — and branches on the value:

```
m == 1  collect (x_table[x], z_table[z]) into a point list
m == 2  track the min and max x index; record z_table[z]
m == 3  track the min and max x index; record z_table[z]
```

The marker-1 points go to `FUN_004f0b30` with three output arrays, which is a
curve fit: they define a **path along the wave**. Markers 2 and 3 each delimit
a **span of x** by their extreme indices and contribute one z position apiece,
which the engine binary-searches back into a grid index against the z table.
So they are zone boundaries, told apart from each other but not yet named.

That walk independently corroborates two claims made above from the loader
alone: the marker plane is at `+0x2400`, and x is the outer axis.

The four trailing values default to 128 and the engine widens them to floats.
The fourth is **128 in all 6,075 shipped points** while the first three range
over 0 to 255 and are equal in 78% of points. Read with 128 as unity — the
convention a doubling blend mode wants — that is an RGB tint with an unused
alpha.

### What the update path has given up so far

The 81 references to the loaded struct all sit between `0x5bb1e0` and
`0x5c70a0`, a contiguous wave subsystem. Reading into it has settled `marker`
(above) and these:

- **Two coordinate tables, one per axis.** `DAT_00949848` is indexed by the x
  index and `DAT_00951b78` by the z index, and the engine binary-searches the
  z table to turn a z position back into a grid index. The axes really are
  separable, which is what lets the non-uniform spacing work.
- **Six modes, each with its own runtime buffer.** The tail of `FUN_005bc3e0`
  loops setting `DAT_00684310 = i` and reading `(&PTR_DAT_00684508)[i]`, and
  it runs exactly 6 times — the cursor steps 6 dwords from `0x950ee0` to
  `0x950f70`. The six pointers are `0x92bcd8`, `0x90d5f0`, `0x92c370`,
  `0x951fd0`, `0x951bf8` and `0x90e0d0`: all in the wave's own BSS, so a mode
  selects a **runtime** state buffer rather than static content in the exe.
  What fills those buffers is a layer further down. This is also a third,
  independent confirmation that there are exactly six modes.
- **A surface query.** `FUN_005be520(x, z, buffer, 1)` evaluates the wave at a
  point — what the physics would call for the height under a surfer.
- **Four z thresholds** sort a sample into zones 0 to 3 with a normalised
  parameter `1 - (z - lo) / (hi - lo)`, so the wave is treated as banded
  across its axis of travel.

Still unread: what a mode's buffer holds and what `FUN_005bffb0` does with it,
which is what actually deforms the grid. The static grid is a shape, not an
animation; `.BREAK` and the `wavedata` column drive it.

### Corpus

`every_wave_grid_is_conformant` and `every_beach_names_a_wave` assert: 27
grids, all magic `0xadf654ad`, all version 2, all 15 x 15, **6,075 points**,
the fourth trailing value 128 in every one, x drift under 0.03 and z span over
33 within every column, and Jaws' height span 8.724192. Then 33 `.BEACH`
files, 96 wave rows, scales {0.80: 1, 0.95: 29, 1.00: 36, 1.05: 29, 1.20: 1},
the unnamed trailing column `1000` in all 96, and **93 of 96** rows resolving
their grid in their own stash. The three misses are one shipped-asset bug:
`TEA EVE.BEACH` spells its grid `teaeve` while the file is `TEA EVE.WAVE`,
with the space — the same class of slip as `LENSFLARE.ENT`'s missing
`chunkend`.

## 4a. `WAVEDATA.DAT` — everything about the wave that is not its shape

The `.BEACH` table's `wavedata` column names a line in one global file in
`SYSTEM.ST2`. It is the largest table of tuning values the game ships, and its
loader `FUN_005c2850` is about as plain as a loader gets:

```
read "wavedata.dat"
cursor = 0x92c6c8
do {
    sscanf(line, "%[^,], %f, %f, ...", cursor + 0x00, cursor + 0x20, ...)
    line = strchr(line, '
') + 1
    cursor += 0x248
} while (cursor < 0x930fc0)
```

Three numbers in that loop settle the format with nothing left to guess:

- the stride is `0x248`, and a `0x20`-byte name buffer plus 138 four-byte
  values is `0x20 + 0x228 = 0x248` **exactly**;
- `(0x930fc0 - 0x92c908) / 0x248` is **exactly 31**, and the file has exactly
  31 lines;
- the format string at `0x684cb8` has **exactly 139 conversions**, and the
  lines have exactly 139 fields.

### The conversions are not all floats

The format reads 128 values with `%f`, **seven with `%x`** and **three with
`%d`**, writing integers into slots that live in the same array as the floats.
The file agrees precisely: the columns holding `0x` literals are exactly the
seven the format reads with `%x`.

That agreement was worth checking, because a first pass transcribed the format
string by hand, got two `%f` groups wrong, and appeared to show the data
misaligned against the parser from column 90 on — which would have meant the
engine silently reading colours as floats. Reading the bytes back out of the
exe at a computed offset showed the conversions are at 92/93/94, matching the
data. No misalignment exists. The corpus test now asserts the agreement slot
by slot so the mistake cannot come back.

Slot numbers below are **value indices**: slot 0 is the first number after the
name, one less than its column in the file.

The `%x` slots form three `colour, 0, colour` triples at 31/32/33, 61/62/63
and 91/92/93, with alpha bytes of 0x00, 0x20, 0x40, 0x7f and 0x80 — so alpha
carries meaning. They are hand-authored: the file mixes `0x00D2E3F8` and
`0x00a0a8a0` in the same column.

### One shipped bug

`GLAND2` slot 63 is `0x7fdefefef` — **nine hex digits**, a stray-digit typo and
the only malformed literal in the file. The engine cannot reject it, so the
reader accumulates digits with wrapping the way a naive `scanf` does, giving
`0xfdefefef`: an intended half alpha of `0x7f` becomes a near-opaque `0xfd`.
If that slot is a blended colour, the bug is visible in the shipped game. The
original's `%x` behaviour on an overflowing literal is implementation-defined,
so this is the likely reading rather than a confirmed one.

### Structure recovered from the shape of the data

The file holds 25 real beaches plus **six developer entries** — `test_big_wave`,
`test_buoy`, `test_icon`, `test_moving_wave`, `test_no_tube`,
`test_small_wave` — and the binary keeps a `Test Big Wave` debug-menu string to
reach them.

Across the 25 real beaches, 32 of the 138 values are zero everywhere, 26 are
constant and non-zero, and 80 vary. The constants fall into a pattern: slots
52, 56 and 60 are constant at 15, 1 and 1, and so are 82, 86 and 90 — exactly
30 later, and the second colour triple is 30 after the first.

Comparing those two spans slot by slot, **25 of 30 agree on both conversion
type and shape** (zero / constant / varying), including the colour triple's
position and a nine-slot run of zeros. The five that differ are all at the
trailing edge, where the shared structure runs out. So the record contains two
parallel 30-slot sub-blocks at 52 and 82, each laid out as a constant, three
varying values, a constant, three more varying, a constant, a colour triple, a
few varying values, then zeros.

Counts, sizes, lifetimes and a colour ramp is what a particle emitter's
parameters look like, and the wave has visible spray off the lip and off the
board. But that is a reading of the shape, not something the loader states, so
the blocks are exposed as `SUB_BLOCKS` and left unnamed.

### What is not known

What any individual slot *means*. The loader reads all 138 positionally and
names none of them, so attributing them needs the readers in the wave
subsystem at `0x5bb1e0`..`0x5c70a0`, which is still unread. The reader gives
exact, typed access to every value and claims nothing about semantics.

## 4b. `.BREAK` — how the wave breaks

`.WAVE` is one static grid. This is the motion: a timeline of up to eight
keyframes, each a time and a **probability distribution** over six named break
shapes. At the start of a wave the engine rolls once per keyframe to decide
which shape that break uses, or whether it happens at all.

The parser is `FUN_004ab0f0`. It dispatches on `spawn`, `event` and `break`,
and prints `Unexpected token "%s"` for anything else. For `break` it reads a
name, a `%f` time, and a `%f` third column that **defaults to 1.0** when the
line omits it, then calls `FUN_005bd630`, which:

1. resolves the name against a six-entry pointer table at `PTR_DAT_00684318`,
   in the order **Rush, BigRush, Surge, BigSurge, Tongue, BigTongue**. A name
   matching none of the six makes it **return having recorded nothing**, with
   no warning, and the comparison is exact;
2. finds the keyframe for that time in a list kept sorted by time, appending
   one if there is none;
3. **adds** the third column to that keyframe's slot for that mode;
4. then clamps the six to total 1.0:

```
fVar5 = weight; for (6 times) fVar5 += keyframe.mode[i];
if (1.01 < fVar5)  weight = weight - (fVar5 - 1.0);
```

### The six values are probabilities, and exactly one mode wins

`FUN_005bddf0` is what consumes them, once per keyframe:

```
*rng = *rng * 0x41c64e6d + 0x3039;
iVar4 = 0; fVar2 = 0.0;
do {
    fVar2 += *pfVar6;
    if ((rng_high & 0x7fff) * 3.051851e-05 < fVar2) break;
    iVar4++; pfVar6++;
} while (iVar4 < 6);
keyframe.field_at_0 = iVar4;
```

`3.051851e-05` is 1/32768, so that is a uniform draw in [0, 1) walked against
the **cumulative** weights: roulette-wheel sampling. One mode fires per break,
chosen with the authored odds, and the winning index is written into the
keyframe's first dword -- a field an earlier pass had marked unused.

When the weights total less than one the loop falls through all six and leaves
the index at **6**, meaning no mode at all. `FUN_005bd8a0` confirms it
outright: it skips such keyframes, advancing the cursor until it finds a real
one, so a skipped break leaves the previous one in place rather than stopping
the wave.

```
while (DAT_00684310 == 6) { DAT_00938748 += 8; DAT_00684310 = *DAT_00938748; }
```

**A total below one is therefore deliberate.** Jaws' second keyframe totals
0.90, which is a 10% chance that break does not happen. Of 395 shipped
keyframes, 354 total under 1.0 and only 41 are certain to fire.

### Correction

A first pass read the six as **blend weights** and had the wave as a weighted
mixture of six shapes. The clamp and the totals are equally consistent with
that, so the data alone could not separate the two readings -- it took
`FUN_005bddf0` to settle it. They are a probability mass and exactly one mode
wins, which is why the reader now exposes a sampler rather than an
interpolator. The engine's generator is reproduced exactly, constants and
draw order included, because which break a wave uses is one of those draws and
a replay will not match otherwise.

### The keyframe record

Stride `0x10c`, keyframe count at `+0x04`, keyframes from `+0x08`, each 8
dwords: the **chosen mode index**, the time, then the six weights. So a record
holds `(0x10c - 8) / 32` = **8 keyframes**, and a ninth would run into the next
wave's record. No shipped file has more than **7** distinct times, so the
authors stayed inside the limit with a slot spare. The reader reports an
overflow rather than imitating the overrun.

### Four shipped bugs

- **`JEFFERSONBAY2_C.BREAK` does nothing at all.** All twelve of its `break`
  lines spell the modes `tongue`, `surge` and `rush` in lower case, the engine
  matches none, and the file contributes no keyframes. Those are the only
  twelve lowercase mode names in the corpus, and the consequence is exact:
  with every weight zero the cumulative sum never passes the roll, the index
  lands on 6 every time, and Jefferson Bay's C wave -- the highest-scoring one
  -- never breaks.
- **`JAWS2_C.BREAK` at time 130** is the one keyframe in the game that trips
  the clamp: Tongue 0.10 + Surge 0.70 + Rush 0.30 = 1.10, so Rush is quietly
  reduced to 0.20. After the clamp, **41** keyframes total exactly 1.0 -- the
  40 authored that way plus this one, landing on the figure the authors hit by
  hand.
- **The three `Big*` modes are never used.** Zero occurrences across all 95
  files, including `JAWSBIG` and `MAVBIG`, which use the plain names. Half the
  mode table is dead.
- **`MAVERICKS_C.BREAK` lost a space, and with it a break.** Its last line is
  `break Rush 1450.25`, where the author meant `break Rush 145 .25`. Two
  things in the same file prove the intent: the event list fires `tube_spit`
  at 145 with no break to pair with, and the line above is
  `break Rush 110 .25` -- the same weight. The damage is double. The break
  intended at 145 never exists, and a spurious keyframe appears at **1450.25**,
  roughly eight times later than any other keyframe in the game, so it never
  fires either. It also carries Rush at weight **1.0** rather than 0.25,
  because the swallowed `.25` left the third column absent and the parser
  defaults it to 1.0.

  This is the only keyframe time in the game that is not a multiple of 5 --
  out of 1,060 `break` lines -- which is what made it findable at all.

### Corpus

`every_break_script_is_conformant` asserts 95 files, 395 keyframes, every
total at or below 1.0, 41 at exactly 1.0, exactly one clamped insertion, a
largest script of 7 keyframes, zero use of the `Big*` modes, keyframes in time
order, and `JEFFERSONBAY2_C.BREAK` as the one inert file. It also pins the
`MAVERICKS_C.BREAK` typo: exactly one keyframe time in the corpus is not a
multiple of 5, and it is that one.

The sampler has its own tests, including statistical ones: over 200,000 draws
Jaws' first keyframe produces Rush, Surge and Tongue within 1% of the authored
10/70/20, and its second, totalling 0.90, skips at a rate within 1% of 10%.

### What is still unknown

**What the six shapes do.** The names resolve to indices, the sampling picks
one, and `DAT_00684310` holds the winner for the rest of the wave code -- but
what that code then does to the grid is in the update path, still unread.
Until it is, no reimplementation can deform a wave, and the viewer deliberately
does not try: it tints the surface by the current mode instead of inventing a
deformation.

**The unit of `time`.** Values run **10 to 175** in steps of 5, plus the single
malformed 1450.25 above, and that range holds regardless of a wave's physical
extent: Sebastian's grid spans x -38..77 while its breaks reach 160 and 165.
So it is a position along the ride, not a distance along the crest. The
distance reading was tested and ruled out, and re-tested against the marker
path rather than the grid once that path was recovered -- the marker-1 path
turns out to share the grid's x extent exactly in all 27 files, so it gives
no different answer. The viewer's clock rate is therefore a presentation
choice, labelled as such.

An earlier pass recorded this range as 10 to 165. That was wrong in two ways:
the true ceiling among the well-formed times is 175, and the corpus maximum is
the malformed 1450.25. The conclusion it supported is unaffected, since it
rests on Sebastian's breaks exceeding its grid's extent, which they do either
way.

## 4c. The breaking line — what a mode actually is

`.BREAK` picks a mode; this is what the mode does. Three functions settle it,
and between them the wave's motion stops being a mystery: **the break is a
curve `z(x)` that sweeps along the wave**, and a mode supplies its shape.

### A mode is an object

`FUN_005bd8d0(dt)` installs the chosen mode and schedules it:

```
DAT_0092c368 = (&PTR_DAT_00684508)[DAT_00684310];   // install
if (dt == 0) dt = (now - start) + 1.0;
**(float **)(DAT_0092c368 + 4) = dt;                 // duration into params
fVar1 = DAT_00949840; fVar2 = 0.0;                   // seed with the wave clock
for (off = 8; off < 0x20; off += 4) {
    *(float *)(DAT_0092c368 + off) = fVar2 + fVar1;
    fVar1 = *(float *)(DAT_0092c368 + off);
    fVar2 = *(float *)(*(int *)(DAT_0092c368 + 4) - 0xc + off + 4);
}
DAT_0090e3d4 = 0; DAT_0090e0b8 = 0;
```

So the mode object is:

| offset | contents |
| --- | --- |
| `+0x00` | vtable |
| `+0x04` | pointer to the mode's float parameters; `[0]` receives the duration |
| `+0x08`..`+0x1c` | six **cumulative stage times**, running sums from the wave clock |

Six stages, laid out forward from `DAT_00949840` with each stage's length taken
from the parameter array. `FUN_005bddf0` calls this with
`keyframe[0].time - DAT_00949840`, so the argument is the time remaining until
the next scheduled break.

The six mode pointers in `PTR_DAT_00684508` all land in the wave's own BSS
(`0x92bcd8`, `0x90d5f0`, `0x92c370`, `0x951fd0`, `0x951bf8`, `0x90e0d0`), which
is now explained: they are **constructed C++ objects**, not static tables, so
their vtable pointers are written at run time.

An earlier pass concluded from that those pointers "cannot be read out of the
shipped image". That was wrong, and the next section shows why: each object's
vtable is installed by a one-line static initialiser whose immediate operand
is the vtable address, sitting in plain sight in `.text`.

### The breaking line

`FUN_005bffb0` rebuilds the line whenever the mode changes, filling a z array
from an x array one sample at a time and pinning both ends:

```
z[0]    = flag ? b8 : b4;
z[i]    = FUN_005be2b0(x[i]);        for 1 <= i < n
z[n]    = flag ? b4 : b8;
```

and `FUN_005be2b0(x)` is the line itself, in four stages:

1. **Mirror.** `DAT_00952a20` is the left/right-breaking flag — the same
   distinction as the `wi_tongue_L_*` and `wi_tongue_R_*` icon names. When
   set, x is reflected as `(b4 + b8) - x`. That formula identifies
   `DAT_006840b4` and `DAT_006840b8` as the wave's **x extent**, since
   reflecting about their midpoint is what mirrors a wave end to end.
2. **The mode's curve**, through a virtual call on the installed object:
   `(**(code **)(*DAT_0092c368 + 4))(x)`, clamped to `[b4, b8]`. This is the
   one place a mode's identity enters the geometry.
3. **An optional periodic ripple.** The result is wrapped into one period of
   `DAT_00948c2c`, located in a 6-knot table at `DAT_00948c18` by binary
   search, and evaluated as a piecewise cubic from four coefficient tables at
   `DAT_00948c48`/`c60`/`c78`/`c90` — a cubic spline. `DAT_0090e3d4` selects
   how it blends: 0 takes the ripple alone, 1 and 5 lerp against the plain
   value by `DAT_0090e0b8` in opposite senses, and 2, 3 and 4 skip it. The
   probe loop in `FUN_005bc3e0` sets it to 2, so that pass measures the clean
   mode curve with no ripple.
4. **Phase and rescale.** The value is normalised to `t = (z - b4) / (b8 - b4)`,
   then offset by `_DAT_00948ec0` according to `DAT_00949698`: mode 0 does
   `t + 1 - phase` clamped at 1, mode 2 does `t - phase` and returns `b4`
   outright once it goes negative. Then `t` is scaled back by the span.

That last stage is the motion. A phase subtracted from a normalised position
along the wave, with one variant advancing and clamping and another retreating
and cutting off, is a **break travelling along the crest** — and the six stage
times scheduled in `FUN_005bd8d0` are what drive it.

This was first recorded as an inference from the arithmetic and the schedule
alone. It is no longer only that: decoding the vtable methods below shows the
same six stages driving the curve's own domain across the crest, from a
separate piece of code, so two independent mechanisms agree on the direction of
travel. It still has not been watched frame by frame.

### The six vtables, and what a mode's three methods are

The vtables are reachable after all. Mode 0's object at `0x92bcd8` has three
references besides the pointer table, and two of them lie outside the wave
subsystem because Ghidra never recognised them as code. At `0x5ba118` the
bytes are:

```
c7 05 d8 bc 92 00  a8 d1 63 00     mov dword [0x92bcd8], 0x63d1a8
c3                                 ret
```

A one-line static initialiser installing the vtable. Scanning for the same
`mov dword [object], imm32` against each of the six objects -- read out of
`PTR_DAT_00684508` rather than transcribed -- finds all six:

| mode | object | initialiser | vtable | slot 0 | slot 1 | slot 2 |
| --- | --- | --- | --- | --- | --- | --- |
| 0 Rush | `0x92bcd8` | `0x5ba118` | `0x63d1a8` | `5c6a60` | `5c6d50` | `5c6df0` |
| 1 BigRush | `0x90d5f0` | `0x5ba1a8` | `0x63d1b4` | `5c6a60` | `5c6d50` | `5c6df0` |
| 2 Surge | `0x92c370` | `0x5ba238` | `0x63d1c0` | `5c6a60` | `5c6be0` | `5c6c40` |
| 3 BigSurge | `0x951fd0` | `0x5ba2c8` | `0x63d1cc` | `5c6a60` | `5c6be0` | `5c6c40` |
| 4 Tongue | `0x951bf8` | `0x5ba376` | `0x63d1d8` | `5c6f10` | `5c7240` | `5c6c40` |
| 5 BigTongue | `0x90e0d0` | `0x5ba426` | `0x63d1e4` | `5c6f10` | `5c7240` | `5c6c40` |

The vtables are **12 bytes apart and consecutive in mode order**, so each holds
exactly three methods. Two things follow immediately.

First, **each `Big*` mode's vtable is byte-identical to its plain
counterpart**, and the pairing falls exactly on (0,1), (2,3), (4,5). That is an
independent confirmation of the mode order the string table gave, from a
completely different structure. There are only three distinct behaviours; a
`Big*` mode differs from its twin in data, not in code -- which is consistent
with the `Big*` names going unused in every shipped `.BREAK`.

Second, it corrects an earlier reading. Mode 0's vtable was recorded as "three
entries repeated twice". It is not: that was Rush's three entries followed by
BigRush's identical three.

### Slot 1 is the stage machine, slot 2 is the curve

`FUN_005be2b0` calls **slot 1**, and slot 1 is not the curve -- it dispatches
on `DAT_0090e3d4` and makes a further virtual call to **slot 2**. Decoding all
three slot-1 implementations gives the same shape with per-family
choreography. Writing `c(x)` for slot 2 and `k` for `DAT_0090e0b8`:

| stage | Rush (`5c6d50`) | Surge (`5c6be0`) | Tongue (`5c7240`) |
| --- | --- | --- | --- |
| 0, >5 | `x` | `x` | `x` |
| 1 | `(c(x)-x)*k^2 + x` | `c(x)` | `(1-k)*x + k*r` |
| 2 | `c(x)` | `c(x)` | `r` |
| 3 | `c(x)` | `c(x)` | `k*c(x) + (1-k)*r` |
| 4 | `c(x)` | `c(x)` | `c(x)` |
| 5 | `(c(x)-x)*(1-k)^2 + x` | `(c(x)-x)*(1-k)^2 + x` | `(c(x)-x)*(1-k)^2 + x` |

Rush fades its displacement in quadratically; Surge snaps straight to the full
curve. Tongue is the elaborate one: it evaluates **a second spline of its own**,
`r`, and crossfades identity -> `r` -> `c` across stages 1 to 4. Tongue is the
only mode with three shapes, and correspondingly the only one whose slot 0
fits two splines (two calls to the fitter, at `0x5c708f` and `0x5c71e2`).

**This identifies the style selector.** `DAT_0090e3d4` is the break's
**lifecycle stage, 0 to 5**, and `DAT_0090e0b8` is progress within the current
stage. Stage 0 is "not breaking yet" -- every mode returns the input unchanged,
and the ripple in `FUN_005be2b0` plays alone. Stages 2 to 4 are the full
curve. Stages 1 and 5 ease in and out. That is exactly six stages, matching the
**six cumulative stage times** `FUN_005bd8d0` writes to `+0x08..+0x1c`, so the
schedule and the selector are the same six things.

### The curve itself

Slot 2 has two implementations, and they differ by a single instruction.
`FUN_005c6c40` (Surge and Tongue) is:

```
s     = stage==1 ? k : stage==5 ? k+1.0 : 1.0
u     = (x - this->0x250) + (s - 1.0) * SPAN       ; SPAN = this->0x1d4
t     = clamp(u, 0.0, SPAN)
i     = binary search of t over 6 knots at this->0x1c0
dx    = t - knot[i]
r     = ((C3[i]*dx + C2[i])*dx + C1[i])*dx + C0[i]
return r + x
```

`FUN_005c6df0` (Rush and BigRush) is byte-for-byte the same but for one extra
6-byte instruction, giving `s = 2.0 - k` at stage 1 instead of `s = k`.

Since the domain is shifted by `(s-1)*SPAN`, that one instruction is the
difference between entering from one end of the crest and the other:

| stage | Rush shift | Surge/Tongue shift |
| --- | --- | --- |
| 1 | `+SPAN` down to `0` | `-SPAN` up to `0` |
| 2-4 | `0` | `0` |
| 5 | `0` up to `+SPAN` | `0` up to `+SPAN` |

So **the break front slides along the crest, entering from one side and leaving
by the other**, driven by the scheduled stage times. The motion no longer has
to be inferred from arithmetic alone; it is the stage machine.

Two further details are load-bearing. `this->0x1d4` is `0x1c0 + 5*4`, the
**last knot**, so the clamp is to the spline's own domain rather than to an
unrelated constant. And the closing `+ x` means the curve returns a
**displacement in the same space as its input** -- which is consistent with
`FUN_005be2b0` clamping the result to `[b4, b8]`, the same pair the mirror
identifies as the input's extent.

### The object layout

Slot 0 is a rebuild method, called on all six modes from the top of
`FUN_005bd140`:

```
ppuVar17 = &PTR_DAT_00684508;
do { (**(code ***)*ppuVar17)(); ppuVar17++; } while (ppuVar17 < 0x684520);
```

`0x684508 + 6*4 = 0x684520`, so exactly six calls. Its own call to the spline
fitter, at `0x5c6bcf`, names every table at once:

```
push [esi+0x238] ; a      push [esi+0x220] ; b
push [esi+0x208] ; c      push [esi+0x1f0] ; d
push 6           ; n
push [esi+0x1d8] ; y      push [esi+0x1c0] ; x
call 0x4f0b30 ; add esp, 0x1c
```

which pins the mode object:

| offset | contents |
| --- | --- |
| `+0x00` | vtable |
| `+0x04` | pointer to float parameters; `[0]` receives the duration |
| `+0x08`..`+0x1c` | six cumulative stage times |
| `+0x20` | count of baked breakpoints |
| `+0x24`/`+0x28`/`+0x2c` | pointers to breakpoint positions, widths, run lengths |
| `+0x1b8`, `+0x1bc` | the two parameters slot 0 samples an engine spline at |
| `+0x1c0` | spline knots, 6 floats |
| `+0x1d8` | spline values, 6 floats |
| `+0x1f0`/`+0x208`/`+0x220`/`+0x238` | cubic, quadratic, linear, constant terms |
| `+0x250` | the origin slot 2 subtracts from `x` |
| `+0x25c`.. | Tongue only: a second six-table group, same layout |

Six tables of six floats, `0x18` apart, then a scalar. The table at `+0x1d8`,
unaccounted for until the fit call was read, is the spline's **y values**.

### The fitter: `FUN_004f0b30`

One routine fits every curve in the subsystem, from eleven call sites. Three
of those sites sit inside the unrecognised vtable methods, which is why a
caller list under-reports it -- Ghidra names five functions, and a byte scan
for `call rel32` targeting `0x4f0b30` finds eleven sites.

It is a **natural cubic spline** solved by the Thomas algorithm, and the
boundary condition is explicit rather than inferred: `param_4[0] = 0.0` and
`param_5[n-1] = 0` zero the second derivative at both ends. The back
substitution carries the classic thirds (`0.33333334` appears literally).

```
FUN_004f0b30(x, y, n, d, c, b, a)
    s(t) = a[i] + b[i]*dt + c[i]*dt^2 + d[i]*dt^3,   dt = t - x[i]
```

The order `d, c, b, a` is confirmed twice over, by two unrelated sites: the
call pushes the tables in that order, and slot 2 reads them back by Horner's
method as the cubic, quadratic, linear and constant terms. It is reimplemented
in `ksps_formats::spline`, which also reproduces the engine's binary search and
its `f32` array rounding.

`FUN_005bd140` also builds the **ripple** spline the same way -- knots
`0x948c18`, values `0x948c30`, coefficients `0x948c48`/`c60`/`c78`/`c90`, with
the period `DAT_00948c2c` being `0x948c18 + 5*4`, the last knot. "The span is
the final knot" therefore appears at two unrelated sites and is a convention of
this engine, not a coincidence. Both fit sites also **de-duplicate equal knots**
first, nudging a repeat upward, because the fit divides by the knot spacing.

### The marker planes, measured

`FUN_005bc3e0` fits the marker-1 points at `0x5bc72b`, with knots at
`0x949078` and coefficient tables at `0x951178`/`1b8`/`1f8`/`238` -- a
**different** spline from the one slot 0 samples, so the two must not be
conflated.

The marker-1 points make a fittable path only if the data cooperates, which is
a claim about the shipped files. Measured over all 27:

- the number of marker-1 points **equals** the number of distinct x columns
  they occupy, in every file: at most one per column;
- the x sequence is **strictly increasing**, in every file;
- counts run 9 to 14 of 15 columns, 310 points across the corpus;
- the marker-1 x extent **equals the grid's x extent** in every file, so the
  path always includes the first and last column and spans the whole crest;
- **marker 2 appears exactly 5 times and marker 3 exactly 2 times in all 27
  files.** Nothing in the loader enforces either number, so those are
  authored structure.

`every_marker_path_is_fittable` asserts all of that, and additionally fits
each file's path with the engine's own spline and checks it interpolates its
knots.

### The per-mode constants, recovered

Each object sits at a fixed BSS address, so its initialisation is a run of
`mov dword [absolute], imm32` with computable destinations, and Ghidra's
failure to call it a function does not hide it. Scanning per field recovers
every constant. The six records sit back to back: 0x38 bytes apart for the
four simple modes, 0x68 for the two Tongues, which carry a second spline.

One record is `+0x1b8`, `+0x1bc`, six stage parameters, then six multipliers.
`FUN_005bd8d0` lays the stage *start* times out as running sums of the first
five parameters, and the per-frame machine `FUN_005bece0` indexes the array
**by the current stage** to get that stage's length:

```
dur = params[stage]
if (dur == 0) k = 1.0                               // advance immediately
else k = (clock - stage_start[stage]) / dur
```

So entry `n` is stage `n`'s duration. The engine overwrites entry 0 at install
time with the wait until the scheduled break, leaving five real constants:

| mode | `+0x1b8` | `+0x1bc` | stage 1 | 2 | 3 | 4 | 5 | whole break |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Rush | 5.0 | 10.3 | 10 | 2.5 | **0** | **0** | 10 | 22.5 |
| BigRush | 4.5 | 11.0 | 12 | 2.5 | **0** | **0** | 12 | 26.5 |
| Surge | 5.0 | 10.3 | 10 | 2.5 | **0** | **0** | 10 | 22.5 |
| BigSurge | 4.5 | 11.0 | 10 | 2.5 | **0** | **0** | 12 | 24.5 |
| Tongue | 4.5 | 11.0 | 8 | 1 | **8** | **1** | 10 | 28 |
| BigTongue | 4.7 | 11.5 | 8 | 1 | **8** | **1** | 12 | 30 |

Three things make this table trustworthy rather than merely transcribed.

**The zeros line up with the code.** A mode's stages carry non-zero length
exactly where its vtable slot 1 does something different. Rush and Surge
collapse stages 2 to 4 into one behaviour and are given no time for 3 and 4;
Tongue is the only mode whose dispatch distinguishes all four, and the only one
given time for all four. The dispatch lives in code, the durations in a data
table, and they agree about which stages exist. A zero-length stage is not
skipped by a special case either — `FUN_005bece0` divides by the duration, so
zero yields `k = 1.0` and the machine steps past in one frame.

**The totals fit the keyframe spacing.** A whole break runs 22.5 units for
Rush and Surge and 28 for Tongue. Jaws' keyframes sit 20 to 35 units apart, so
each break finishes about as the next falls due — which is what you would
expect of durations and would be a coincidence otherwise.

**Stage 5's duration is what separates a `Big*` mode from its twin**: 10 for
every plain mode, 12 for every `Big*` one, with no exceptions. Since each
`Big*` vtable is byte-identical to its counterpart's, the difference between
them had to be data, and this is the datum.

### Correction

An earlier pass recorded that last value as a `big_marker` — a name taken from
its *values*, 10 against 12, rather than from its role. It is stage 5's
duration, indexed by `FUN_005bece0` exactly like the other four, and the
look-ahead test at `0x5bee2d` adds it to `stage_start[5]` to get the moment the
whole break ends, which only makes sense for a length.

Reading it as a marker had a visible consequence, which is how it was caught.
With no duration for stage 5, the reimplementation left the stage machine
parked at stage 5 with `k = 0` — **full displacement, frozen**. The wave
snapped to broken within a second of the first keyframe and stayed that way,
so what should have been a break travelling and releasing looked like a slight
initial shudder. Past the end of stage 5 the break is now over, reported as
stage **6**, the same "no mode" value the roulette sampler uses when it falls
through, and every mode returns to the identity so the water rests between
breaks.

A third field, at `this+0x1b4`, points at six multipliers. Read from each
mode's own pointer rather than by assuming a stride, they are **identical for
all six modes**: `0, 0.25, 0.5, 0.5, 2.75, 3.75`.

An earlier pass reported these per mode as "six monotonic floats following the
stage parameters", with different values for BigSurge and Tongue. That was
wrong: it assumed a 0x38 stride and read the *next* mode's table. The record
is `table[6]`, then the `+0x1b8`/`+0x1bc` pair, then `params[6]`, which the
pointers confirm for all six — `table + 0x18` is the sample pair's address
every time.

All of this is in `ksps_formats::breakfile::MODE_PARAMS`, with the
cross-checks as tests.

### How a mode becomes a curve, and where the break is

Slot 0 writes `delta * multiplier[i]` into **both** the knot and the value
array, where `delta` is the distance between the mode's two sample points.
Equal knots and values fit to the identity function — a straight line
satisfies the natural boundary conditions exactly. What stops it being the
identity is the next step: slot 0 nudges the one **repeated knot** (index 3)
up by `delta` before fitting.

```
knots  = delta * [0, 0.25, 0.5, 1.5, 2.75, 3.75]     <- index 3 nudged
values = delta * [0, 0.25, 0.5, 0.5, 2.75, 3.75]
```

So between those two knots the value barely advances: a **plateau**. The
plateau is the break. Everything else about a mode — the easing, the stage
machine, the direction of entry — is about moving that plateau along the
crest.

And the plateau's resting position collapses to something simple. With
`origin = v2 - 1.5*delta`, the plateau runs from `0.5*delta + origin` to
`1.5*delta + origin`, which is exactly `v1` to `v2`:

> **A mode breaks the crest between its two sample points.** Rush and Surge
> break columns 5.0 to 10.3; Tongue and BigSurge 4.5 to 11.0; BigTongue 4.7
> to 11.5.

#### The check that makes this credible

Those constants are compiled into `kspsOLD.exe`. The crest's column spacing is
authored by hand in each `.WAVE` file. The two have nothing to do with each
other — and in **all 27 files**, the four tightest column spacings fall inside
columns 4.5 to 11.0, the span the constants pick out. Jaws steps 10 to 15
units between its outer columns and 1.8 units at columns 5 to 7.

The level designers sampled the crest finest exactly where the engine breaks
it. That is what you would expect if this reading of the constants is right,
and it is hard to account for otherwise. `the_crest_is_sampled_finest_where_
the_break_sits` asserts it.

#### What moves

`FUN_005be270` maps a fractional column through the knot table by linear
interpolation; with unit widths it returns its argument, so it is the identity
on shipped data. It is reproduced anyway, since a different width table would
make it matter.

The stage machine then slides the plateau, and Rush and Surge differ in a way
the single-instruction difference predicts:

| | stage 1 | stages 2-4 | stage 5 |
| --- | --- | --- | --- |
| Rush | enters from `+span`, retreats to rest | at rest | returns to `+span` |
| Surge, Tongue | enters from `-span` | at rest | leaves to `+span` |

**Rush breaks out and back; Surge and Tongue cross the whole crest.** Both are
asserted in `every_mode_curve_breaks_somewhere_on_its_wave`, which builds all
81 curves (27 waves x 3 distinct modes) and checks the plateau exists, is
flatter than an equal span elsewhere, travels, and never leaves the wave.

This is implemented in `ksps_formats::wavemode`, and the viewer animates it on
`[c]`: a band marking where the break currently is, positioned entirely from
recovered numbers. Its opacity and thickness are presentation; its position
and width are not.

### The surface query, and what `WAVEDATA.DAT` animates

`FUN_005be520(_, x, out, flag)` is the per-point surface query, and it is a
**separable bicubic**: one cubic in x per z row, every row evaluated at the
query x, then a fresh cubic fitted through those values over z.

```
i = binary search of x in the x coordinate table;  dx = x - x_table[i]
for each z row j:
    A[j] = (((dx*c3 + c2)*dx + c1)*dx + c0) * scale     ; row stride 0x100
    B[j] = (((dx*d3 + d2)*dx + d1)*dx + d0) + offset
FUN_004f0b30(row_indices, A, z_count, out+0x00,  out+0x40,  out+0x80,  out+0xc0)
FUN_004f0b30(row_indices, B, z_count, out+0x100, out+0x140, out+0x180, out+0x1c0)
```

So it leaves two cubics in z, as eight coefficient arrays — `0x200` bytes, or
**128 floats**. That is exactly the payload `FUN_005c1c60` copies into its
point record, which is an independent confirmation of the buffer's size and
shape from a function that only consumes it.

The second fit's knots are **row indices**, not z coordinates, so a query is
`(x coordinate, row index)`.

#### Two oscillators, driven by four `WAVEDATA.DAT` slots

The `scale` and `offset` above come from `FUN_005be820` and `FUN_005be8f0`,
which share a shape: divide a phase by `2*pi` (`0x63e1c8`), multiply by a
per-beach **rate**, multiply by 1000, take the result modulo 1000, index a
table at `0x63d228`, and multiply the result by a per-beach **amplitude**.

```
FUN_005be820:  scale  = 1.0 - SINE[(phase/TAU * rate * 1000) % 1000] * amp
FUN_005be8f0:  offset =       SINE[(phase/TAU * rate * 1000) % 1000] * amp
```

The `1.0 -` on one and not the other is exactly right for a multiplicative
against an additive term: the scale oscillates about unity, the offset about
zero.

That table is 1000 `f32` ending exactly where the `2*pi` constant begins, and
it is a **sine table sampled at bucket midpoints**: `sin(2*pi*(i + 0.5)/1000)`
matches to 3e-8, while assuming whole buckets is out by 3.1e-3 — the half
bucket itself. No entry reaches unity, which is the giveaway.

**This is the first identified consumer of the `WAVEDATA.DAT` fields**, and it
takes four slots, not two:

| slot | role | shipped range |
| --- | --- | --- |
| 10 | offset amplitude | 0 .. 0.3 |
| 11 | offset rate | 0.1 .. 0.8 |
| 12 | scale amplitude | 0 .. 0.1 |
| 13 | scale rate | 0.1 .. 0.3 |

An earlier pass read each oscillator as using a *single* field. It does not:
the field inside the sine's argument is a rate, and the amplitude is the
adjacent slot, applied to the output. A 4 to 10 percent breathing about unity
and a small vertical bob are what the shipped values give, which is
physically sensible for water.

Slots 2, 3, 6, 7, 8 and 9 are also copied into globals by the initialiser;
their uses are not yet known.

#### The record base, which is easy to get wrong

`FUN_005c2850`'s cursor starts at `0x92c908`, steps `0x248` and runs while
below `0x930fc0` — 31 records, as documented above. But **that cursor points
past each record**: the name buffer is at `cursor - 0x240` and the first float
at `cursor - 0x220`. So record 0 begins at `0x92c6c8`, slot 0 sits at
`0x92c6e8`, and a displayed address converts as:

```
slot = (address - 0x92c6e8) / 4
```

Taking the cursor for the base makes every field offset come out negative,
which is what first suggested the addresses were wrong rather than the base.
The float span `cursor-0x220 .. cursor+8` is `0x228` = 552 bytes = 138 floats,
which closes against the record size.

#### The check that tests it

`OPEN SEA` is the corpus's flat-water control: its `.WAVE` has a y spread of
exactly 0.00 on every axis. If slots 10 and 12 are the oscillator amplitudes,
then the one beach with no wave should have no amplitude — and **both are
exactly 0**, with its rates left at the shared template values where they
cannot matter. That is a prediction the reading had to satisfy and could
easily have failed. `the_flat_beach_has_no_surface_oscillation` asserts it,
along with every real beach's amplitudes lying in a range consistent with
water.

#### The grid is separable in x but not in z

`FUN_005bb870` builds its x table from plane `0x1400` stepping `i*4` — **row
0's** x values — and its z table from plane `0x1c00` stepping `0x40` —
**column 0's** z values. It then treats the grid as separable.

Measured against the authored grids, that is nearly exact in x and badly wrong
in z:

| axis | worst deviation from the engine's table | where |
| --- | --- | --- |
| x | **0.029** | `BELLS.WAVE` (7,10) |
| z | **25.2** | `MAVBIG.WAVE` (4,9) |

The height field is reconstructed **exactly** at every one of the 6,075 grid
points once the query is made at the engine's own x table entry rather than a
point's authored x. But the engine's answer to "where in the world is row 9"
comes from column 0 alone, and the authored columns disagree by up to 25 units.
So the row-to-world-z mapping is an approximation the engine accepts, not a
faithful reading of the grid.

This matters for a reimplementation: the physics surface is the engine's
separable one, not the grid as authored. `the_engine_surface_reproduces_every_
grid_point` asserts the exact height reconstruction and both deviation bounds,
including that z is *not* separable — a test that would fail if the shipped
grids were more regular than measured.

`ksps_formats::wavemode::Surface` implements it, and the viewer cycles to it on
`[w]`: 6,272 triangles of the engine's own interpolation against the grid's
392.

### The breaking line is a sampling displacement

`FUN_005c0030` is the consumer, and it settles what the breaking line is for.
It walks the line array and, for each entry:

```
x    = DAT_00951088[i]          // the vertex's own x, a uniform sample
line = DAT_00948dd0[i]          // the breaking line there
j    = binary search of `line` in DAT_00949848    // the x COORDINATE table
w    = (line - x[j]) / (x[j+1] - x[j])
FUN_005be520(x, line, buf, 1)   // the surface queried AT `line`
```

So the mesh is built at **uniform** x, but each column reads its surface
cross-section from a **displaced** x. The breaking line is a horizontal
**warp**: where `line` runs ahead of `x`, the profile from further along the
wave is pulled back, stacking steep water over flat. That is what makes the
lip pitch and curl. The value is a crest position in every use — never a
height, never a blend weight — which is consistent with slot 2 adding its
input back and with the clamp to `[b4, b8]`.

It writes **render vertices**, not the wave struct: output at `DAT_0090e718`,
stride **`0x13` floats** (76 bytes), with slot 0 the x sample, two pairs of
normal components (the second explicitly normalised by `1/sqrt(a^2+b^2)`), a
packed RGBA at slot 6, and UVs at slots 7 and 8 as `scale * coord + offset`
(`0x92bcbc * x + 0x950e28`, `0x92bcb8 * z + 0x950e2c`). A second array at
`DAT_0090cec0`, stride 9 floats, takes the zone id and blend weight. Nothing
writes back to the wave planes or to `PTR_DAT_00684520`, so the authored grid
stays the authored grid and the warp lives only in the vertices.

`FUN_005bcfe0` reads the same array against **three bands** (records at
`0x90ccec`, stride `0x80`, each a `[lo, hi]` pair) with hysteresis
`tol = (b8 - b4) * _DAT_0068453c * 0.5`, recording the start and end indices
of each contiguous run inside a band. Comparing the values against crest
ranges corroborates the positional reading from a second site.

The viewer now draws this as a fourth surface view on `[w]`, rebuilt every
frame: 72 columns, each sampling the profile at its own breaking-line value.
The engine uses eleven, since its x step is `(b8 - b4) * 0.1`; sampling the
same continuous function more finely is a refinement rather than a different
surface. With no break in effect the line is the identity and the surface is
the resting one, so nothing is invented when nothing is breaking.

### What this leaves

**Tongue's second shape.** Tongue's slot 1 crossfades through an intermediate
spline `r` from a second table group on the object (`+0x25c` onward), fitted by
the second call in its slot 0. `ksps_formats::wavemode` does not rebuild it, and
says so: Tongue's stages 1 to 3 fall back to the shapes that do not need it.

**Which way a wave breaks.** `DAT_00952a20` selects the left/right mirror, and
what sets it per beach is not yet identified. The viewer leaves it false.

**The crest taper on the scale oscillator.** `FUN_005be820` also fades its
oscillation along the crest when `DAT_00949698 == 0`, by
`(1 - t)/(1 - DAT_00948ec0)` for crest positions `t` below that phase, mirrored
per `DAT_00952a20`. Not reproduced.

**The remaining vertex slots.** Slots 1 to 3 of the `0x13`-float vertex are
surface-derived but their exact meaning is unread; Ghidra loses two FPU values
to `extraout_ST0` there. `FUN_005c07b0`, `FUN_005be960` and
`FUN_005c0730`/`0770` are also unread.

**Which spline slot 0 samples — resolved.** The two writes to its knot table,
at `0x5bb8e1` and `0x5bb918`, are both inside `FUN_005bb870`, and that
function's fit at `0x5bb9de` names everything:

```
FUN_004f0b30(x = 0x94edc0,        ; knots, a cumulative sum starting at 0.0
             y = 0x949848,        ; values -- the wave's x COORDINATE table
             n = [wave+0x2804],   ; the x sample count
             d/c/b/a = 0x9385c8 / 0x938608 / 0x938648 / 0x938688)
```

So the spline maps **a cumulative crest parameter to an x coordinate**. The
knot loop builds the parameter as a running sum over the grid's intervals,
`0.0` at index 0 and `knot[i] = width[i] + knot[i-1]` after, which makes the
spline an interpolator for "the x coordinate at fractional column 10.3" — the
thing you need to address a non-uniformly sampled crest at even steps.

**This is what the per-mode constants are measured in.** `+0x1b8` and `+0x1bc`
are not x coordinates; they are positions in that parameter space, which is
why they are small numbers like 5.0 and 10.3 on a wave whose x runs
-46 to +165. Every shipped `.WAVE` is 15 columns, so the parameter runs **0 to
14** — and that is exactly the range of the mode knot sets (`0, 7, 9.5, 11,
12, 14` reaches the far end precisely) and of `p5` at 10 or 12. The constants
are hardcoded against a fixed grid size, and the corpus supplies one in every
file. `every_wave_is_fifteen_by_fifteen` asserts both halves of that.

What remains is only arithmetic: reproducing the interval widths the knot loop
sums, which are drawn from the small float arrays around `0x6840f4` and
`0x684134`.

**`FUN_005be520(x, z, buffer, 1)`**, the per-point surface query the physics
would use for the height under a surfer. It takes the mode buffer and fits a
spline of its own.

## 5. `.TER` and `.SCN` — the level graph

`.SCN` is the scene root and names its parts explicitly:

```
"terrain:"     "Indoor.ter"
"script_file:" "Indoor.sx"
"entities:"    entity "FDIRECT01" "_DIR_LIGHT" po <12 floats> light type 2 color ... forcergn "terrain"
```

`.TER` holds the terrain's render mesh plus its spatial structure, all in text:
`regions` / `region` with an `ambient` colour and a `meshfile`, then `portals`,
then `bsp_node` / `bsp_sect` / `bsp_tree` with plane positions, plane normals
and `facerefs` index lists.

So the BSP tree used for collision and visibility is **plain text** and needs
only a tokeniser. The render geometry it points at is XBMESH.

### Cross-check against the mesh work

`python tools/ngltext.py refs` resolves every `meshfile` reference in
`.ENT`/`.TER`/`.TXTMESH` against the mesh names declared *inside* the XBMESH
files: **469 of 476 references resolve (98.5%)**.

That closes the loop from level text to geometry. Three names do not resolve —
`SUNPOSITION000` (5 references), `W3_MORE_BOARDS000`, `DROP000` — which reads
as content referenced but not shipped.

Incidentally, the 487 XBMESH files declare only **201 distinct mesh names**:
the same mesh ships inside many beach stashes, which is exactly what the
engine's "Skipping duplicate mesh %s found in %s" warning exists for.

### 5a. Every scene carries an underwater set

A census of placement types across all 26 `.SCN` files (56 distinct types)
shows five that are near-universal, and their *absences* explain what they are:

| type | scenes | missing from |
| --- | --- | --- |
| `BOTTOM_WALL` | 24 | `COSMOS`, `NEWFRONTEND` |
| `CAMERA_CAPSULE` | 24 | `COSMOS`, `NEWFRONTEND` |
| `LIGHTSHAFTS` | 24 | `INDOOR`, `NEWFRONTEND` |
| `BOTTOM` | 16 | the deep-water breaks, `INDOOR`, + the two above |
| `FISH` | 19 | the cold/deep breaks, `INDOOR`, + the two above |

`COSMOS` and `NEWFRONTEND` are the only two scenes not set in the ocean, and
they are exactly the two without a `BOTTOM_WALL`. All four of the others
occupy the same volume below the water line (`y = 0`): in `JAWS`,
`BOTTOM_WALL` spans y -82..0 at radius 107, `LIGHTSHAFTS` y -30..0 at radius
149, `FISH` y -12..-5. None is visible from above the surface.

So this is a **set dressed for the underwater camera** — what you see during a
wipeout, or from inside a tube. `BOTTOM_WALL` is the surround that keeps the
view from opening onto nothing; `BOTTOM` is the sea bed; `LIGHTSHAFTS` is
god-rays in the water column.

The per-scene choices are physically literate. The ten scenes with no `BOTTOM`
are `ANTARCTICA`, `CORTES BANK`, `JAWS`, `JAWS BIG`, `MAVERICKS`, `MAV BIG`,
`OPEN SEA` — every one a deep-water break where no sea bed would be in sight —
plus `INDOOR`, the wave pool, whose floor comes from its terrain mesh instead,
and the two non-ocean scenes. `LIGHTSHAFTS` is missing from `INDOOR` alone,
because indoors there is no sun.

This also settles what the cylinder at the middle of `JAWS` is for. The
wipeout clips do take the surfer under, but only to about **y = -3**:

```
MS_WIP_FALL_L_1   y -2.98 .. 0.00
MS_WIP_FALL_R_1   y -2.64 .. 0.00
MS_WIP_FALL_B_1   y -2.57 .. 0.00
MS_WIP_FALL_F_1   y -2.44 .. 0.01
```

At -3 the surfer is inside the cylinder but nowhere near its wall or floor, so
`BOTTOM_WALL` is not somewhere the character travels to — it is what the
character *sees* once it is down there. And `JAWS` having a `BOTTOM_WALL` but
no `BOTTOM` is why the viewer shows a bare cylinder with no floor: Peʻahi
breaks over deep water.

## 6. The other text formats, briefly

- `.ENX` — sound banks: `sound_interface:`, `max_voices`, `sound_groups:`,
  `soundgrp:` with `name`/`history`/`sfx`, then `sound:` entries with `file`,
  `freq`, `pitch`, `pitch_var`. The whole audio configuration is readable.
- `.ICON` — the challenge and trick system: `spawn`, `DisplayNextIcon`,
  `DisplayTimer`, `DisplayCounter`, `TimerMult`, `SpecialRepeatWait`,
  `WipeoutTimerSpeed`, `ButtonCombo`, `MaxSame`, `Bonus`, `ButtonQuestion`.
- `.SX` — a compiled script object in text form: `scrobjs`/`scrobj` with
  `statsize`, `datasize`, `Nfuncs`, `xecutabl`, `parmsize`, `Nstrings`,
  `codesiz` and a `code` list. The shipped ones are nearly empty (`codesiz 2`),
  so the scripting VM may matter very little in practice — worth confirming
  before building one.
- `.IFL` — an **image file list**: one stem per line, naming `.tga` authoring
  files whose shipped form is `.DDS`. For characters this is the outfit
  mechanism (`KS_TRSO.IFL` lists the T-shirt and wetsuit torsos), which is
  where the `_T_` / `_W_` / `_P_` infixes come from. See `xbmesh-format.md` §8.
- `.CAM` — bare number columns: a time or distance axis and tuning values.
- `.FON` — font metrics, `;;`-commented.

## 7. `.ENT` — solved, from the loader

An earlier pass tried to infer the grammar from the token stream and got
369/432. That was the wrong method: **chunk balance is degenerate.** In

```
"NEWENT" node "SHOREBREAK" po <12 floats> entity meshfile "Shorebreak000"
chunkend chunkend
```

both `{node, entity}` and `{po, entity}` balance, so counting cannot tell which
token opens a chunk. A greedy search over opener sets does reach 141/141 — by
choosing `po` over `node`, which is wrong. The answer has to come from the
engine.

The entity loader is **`FUN_00571140`**, reached from the `"NEWENT"` string at
`0x67e574`. Its token primitives are small enough to name exactly:

| Function | Meaning |
|---|---|
| `FUN_0058c800(ctx, out)` | read the next token |
| `FUN_0058c950(a)` | `strcmp(token, a) == 0` — accept |
| `FUN_0058c9a0(a)` | `strcmp(token, a) != 0` — expect |
| `FUN_0058c670(ctx, out)` | read a fixed 16 bytes |

`FUN_0058c800` is worth dwelling on: `if (*(int *)(ctx + 4) == 1)` takes a text
path, and otherwise it reads a **4-byte length followed by that many bytes**. So
this is one **dual-mode chunk reader — the same grammar serialised as either
text or binary**, with a flag in the context selecting which. That is why these
text files read like a binary format transcribed one token per line, and why
`.TXTMESH` exists alongside `.XBMESH` ("still using the obsolete multi-mesh
format").

The loader's structure:

```
expect "NEWENT"
read token; expect it == "node"      -> else "expected 'node' chunk"
read the node's quoted name
optionally accept "animid" and read one value
loop: read a keyword and dispatch on
      po, physical, entity, light, partsys, lensflare, conglom,
      char, item, polytube, ladder, sky
      -> anything else raises "unknown chunk"
```

`"node"`, `"po"`, `"sky"`, `"char"` and `"item"` were unnamed data in the
decompilation; `read_bytes` on `0x67becc`, `0x67a884`, `0x67e510`, `0x67e51c`
and `0x67a498` resolves them.

With `po` reclassified as inline (it takes its 12 floats directly) and the
nested chunks the handlers read added (`flare`, `material`, `bone`, `collide`,
`billboard`, plus `PARTICLE` as the second top-level form), the opener set is:

```
node physical entity light partsys lensflare conglom char item polytube
ladder sky flare material bone collide billboard PARTICLE
```

Inline arities, measured over every shipped file: `po` 12 values in all 1,626
uses, `animid`/`meshfile`/`texture` 1, `color` 3, and one value each for
`flags`, `radius`, `speed`, `farrange`, `nflares`, `offset`, `size`, `life`,
`rate`, `variance`, `offaxis`, `offplane`, `offscale`, `growfor`, `fadefor`,
`motion`, `height`, `rotation`, `fadein`, `fadeout`. `capsule`, `visrep`,
`DIRECTION_ORIENTED` and `LOCAL_SPACE` take nothing.

`tools/ngltext.py parse_ent` is a recursive-descent reader over that grammar
and **raises on an unknown keyword**, so a wrong assumption cannot pass
quietly. `entcheck` reports:

> **432 .ENT entries, 141 distinct names; 140/141 parse with a balanced chunk
> stack; 1,627 nodes, 140 meshfile references.**

### The one failure is a bug in the shipped asset

`LENSFLARE.ENT` ends one chunk short. The file has `node` → `lensflare` →
`flare`, three openers, but only two `chunkend` tokens: the author commented
out six further `flare` blocks and the terminator went with them. The engine
tolerates it because the reader stops at EOF. So 140/141 is the correct
result, and the 141st file is broken — not the grammar.

## 7a. `.ENT` is what binds mesh to animation

The biggest thing the grammar buys is the link between the two binary formats.
A character entity looks like this:

```
node "BIP01"
  conglom  meshfile "PERSONALITYKR000"
    collide capsule        (x3)
  node "BIP01 PELVIS"  animid PELVIS
    entity
      bone 0
    node "BIP01 SPINE"  animid SPINE
      entity
        bone 1
      ...
```

So `node` **nests**, mirroring the skeleton, and each node carries both:

- `animid <name>` — the **`.ANMX` node** that drives it
- `bone <index>` — the **`.XBMESH` bone** it moves

`anmx-format.md` §8 previously said the two bind "by name hash". The loader
does hash the name, but the correspondence itself is **declared here**, and
that is why a 40-bone mesh and a 53-node animation coexist: the entity lists
which animation node drives which mesh bone, and animation nodes with no
`bone` drive nothing in the skin.

Verified across the corpus:

- **1,519 of 1,523 `animid` values (99.7%) name a real ANMX node.** The four
  that do not are `PIER`, `PIER_END`, `PIER_EXTRA` and `PIER_MIDDLE`.
- **46 entities declare a bone list. In 46/46 the indices are exactly `0..n-1`
  with no gaps, and in 46/46 the count equals the referenced mesh's own
  `bone_count`** — 40 for `BRUCEIRONS`, 32 for `BOOGIEBOARDER1`, 20 for
  `CAMERAMAN`, 12 for `FATBASTARD`, 9 for `ICEBERG_A`, 7 for `DOLPHIN`.

That last one closes a loose end from the mesh work: `ICEBERG_A` was the single
section whose bone palette held 9 of 9 bones, and here it is again with exactly
9 bones declared.

### The whole asset chain

```
.ST2  container
 └─ .SCN   names its terrain, script and entity list
     ├─ .TER   meshfile -> .XBMESH, plus a text BSP tree
     └─ .ENT   node tree, each node carrying
          ├─ animid   -> an .ANMX node name      (99.7% resolve)
          ├─ bone     -> an .XBMESH bone index    (46/46 exact)
          ├─ meshfile -> an .XBMESH mesh          (98.5% resolve)
          └─ collide / capsule -> collision volumes
```

## 8. The four remaining binary formats

First bytes, for whoever picks these up:

- **`.ANIM`** (26) — `Anm\0`, version `1` at `0x04`, an f32 at `0x08` that
  tracks file length like a duration (0.667 s for `START.ANIM`, 9.333 s for
  `ANTARCTICA_FLYBY.ANIM`), a count at `0x0C`, then records. Names are
  **length-prefixed strings**, not the 6-bit packed keys ANMX uses: a `u16`
  length then the text, e.g. `0b 00 "press start"` and `06 00 "target"`. These
  are the level flyby cameras named in the binary's string table.
- **`.SNMX`** (2) — `SNMX`, then `0x00020000`; the engine's own message is
  "unsupported SNMX version in %s (%d)". Both files share their first six
  dwords. The scene/camera sibling of ANMX, and the only `type 7` entries in
  the ST2 index.
- **`.PANEL`** (39) — `Pnl\0` then version `1`. UI panels.
- **`.MAP`** (1) — `FE_PATH.MAP`, a count of `0x1f` at `0x08` followed by
  float pairs in the 200–400 range. A frontend path.

None is on the critical path for getting a level on screen.

## 4d. `BEACHDATA.DAT` — the per-beach table

One line per beach in `SYSTEM.ST2`, 25 of them, read by a single `sscanf`.
The format string at `0x670798` is the authority on the layout, the same way
`WAVEDATA.DAT`'s was:

```
%[^,] x7, then 81 numbers: 64 %f, 10 %d and 7 %x
```

**88 conversions, and every shipped line has exactly 88 fields.** Two
independent things agreeing on that number is what makes this a reading
rather than a guess. The format string ends with a comma, so each line has a
trailing empty cell; counting it would make every row one field too long.

### The names, and a cross-check

The seven leading strings are an id, a display name, the `.ST2` stem, and
further spellings the front end uses — `CORTESBANK`, `CORTES BANK`,
`CORTESBA`, `CORTEZ BANK`. Two of the seven are **the same on every line**:
`BOTTOM` and `BOTTOM_WALL`.

Those are the underwater set identified in 5a, from the scene graph, long
before this table was read. A per-beach table whose constant columns name
exactly that set is good evidence the table is what it looks like — and the
corpus test asserts both, so the two readings are tied together.

Every beach's stash column also names an `.ST2` that exists on disk, which
anchors the table to the files rather than leaving it free-floating.

### Sixteen columns are the same on every beach

| column | value | | column | value |
| --- | --- | --- | --- | --- |
| 5 | `BOTTOM` | | 59 | 0 |
| 6 | `BOTTOM_WALL` | | 61 | `0xff808080` |
| 18 | 1.5 | | 66 | 1 |
| 39 | 180 | | 76 | `0xff808080` |
| 51 | 0 | | 81 | 1 |
| 52 | 1 | | 84 | 10 |
| 55 | 0 | | 85 | 0 |
| 56 | 0.8 | | 86 | 0.75 |

A constant column in a per-beach table is usually an engine default nobody
lifted out, so a reimplementation can treat these as constants rather than
plumbing them per beach. `CONSTANT_COLUMNS` records them, and the corpus test
checks both directions: that each really is constant across all 25, and that
**no other column is** — so the list cannot silently fall out of date.

### Two blocks with the same shape

Columns 47 and 68 each begin a run that starts with **two ARGB colours**,
continues with pairs of small signed floats, and contains a constant mid-grey
`0xff808080`. The colours are dark blue-greens and blue-greys that differ per
beach, and the float pairs are the size of rates and offsets.

Layered water and sky material parameters — a colour pair and scroll rates —
is the obvious reading, and it is **only a reading**: the consumer has not
been found, so `ksps_formats::beachdata` exposes the fields positionally and
claims nothing about them. Columns 20 to 29 are large signed values in the
hundreds and thousands, in the shape of world-space bounds, and are left
unattributed on the same grounds.

### What this does not contain

It was opened looking for **rider handling**, and nothing in it is obviously
that. The per-beach floats governing a surfer's speed or turning would have
to be among the unattributed columns, and nothing yet ties any of them to the
rider. Recorded as decoded in structure, unattributed in meaning.

## 8a. `.RPL` — the shipped replay demos, decoded from their writer

Three files in `Data/DEMOS`, 155 to 215 KB, which the attract mode plays in
rotation. They matter out of proportion to their size: they are the only
shipped artefact that records **what the game actually did over time**, so
they are evidence about motion that no amount of reading tuning tables can
supply.

An earlier pass guessed at a uniform three-float record and found the
structure "holds for about seventy seconds and then breaks". That was the
wrong shape. The file is sectioned, and the sections are not all floats.

### The writer states the layout

`FUN_004ec220` saves a replay by calling a write primitive
`FUN_004a06d0(ptr, size)` field by field, so nothing here is inferred from
the data:

```
+0x00  u32      surfer id        <- object +0x08, from game +0x294
+0x04  u32      board id         <- object +0x0c, from game +0x28c
+0x08  32       the first 32 bytes of the career record at
                0x6683a8 + level * 0xdc, which begin with its name
+0x28  76       object +0x74 .. +0xbf
+0x74  u32      frames           <- object +0x4c
+0x78  u32      samples          <- object +0x50
+0x7c  u32      alt_samples      <- object +0x54
+0x80  u32                       <- object +0x10
+0x84  frames  * 12   wave track      <- object +0x58
       frames  * 12   input stream    <- object +0x5c
       samples * 80   rider samples   <- object +0x64
       [only when object +0x48 is set]
           frames      * 12  third track
           alt_samples * 80  second player's samples
       u32 n, n bytes   32-byte text lines
       u32 m, m bytes   32-byte text lines
```

That arithmetic lands on the **exact byte length of all three files**, with
the two trailing text blocks where it says and both their lengths multiples of
32. Nothing is left over.

The loader `FUN_004b64c0` reads the header back and confirms it from the other
side: it takes the NUL-terminated name at `+0x08`, looks it up in that same
32-entry `0xdc`-stride career table, and passes `+0x00` to the surfer setter
and `+0x04` to the board setter. The ids resolve to real people —
`REPLAY4`'s surfer id 3 is row 3 of `SURFERDATA.DAT`, Kelly Slater — which is
a third independent agreement on the same four bytes.

The trailing text is a build manifest: 32-byte NUL-padded names ending
`\r\n`, the first block all `PLACE HOLDER` and the second a list of board
and animation assets. Its length differs between files because the build that
recorded them shipped a different manifest, which is why it is read from its
own length prefix.

### Playback names the arrays

`FUN_004ec5d0(flag, dt)` is the replay tick, dispatching on a state word:
record, play, stop. Playback keeps a frame cursor and indexes the two sample
arrays as `cursor >> 2` and `cursor >> 3`. So "one sample per four frames" is
a shift in the code, not a ratio fitted to three files — and `samples` really
is `frames.div_ceil(4)` in all three.

**The wave track** is one 12-byte record per frame: a value and *the same time
twice*, bit-identical in every record of every file. Playback interpolates the
first float straight into `DAT_00938758`, the wave phase accumulator both
surface oscillators and the ripple read. The other two floats go to the
wave-clock module at `0x5778a0`/`0x5778c0`.

**The second array is a packed per-frame record** — partly controller state,
partly animation commands, partly event flags. Controller state together with
the state it produced is what a differential harness needs, which makes this
the most valuable array in the game's data.

What splits the three kinds apart is a one-line function. `FUN_004eb830` does
`word1 &= 0x3e1fc000`, which **keeps** bits 14–20 and 25–29 and **clears** bits
0–13, 21–24, 30 and 31. The bits it keeps are exactly the bits the packer
`FUN_004eb840` writes — no overlap, nothing left over — and `FUN_004ed290`
calls it at frame 0 and again for the next frame after each sample. So the
cleared fields are not sampled from the player at all: they are accumulated
during the frame by whatever performs the event, and wiped before the next.

| word | bits | what | evidence |
| --- | --- | --- | --- |
| 0 | 0–6 | the **rider's state id** | player `+0x2c`, previous frame `+0x30` |
| 0 | 7–10 | its sub-state | player `+0x34`, previous frame `+0x38` |
| 0 | 11–20 | animation channel A clip id | player `+0x210`; compared, then `FUN_004ccc70` starts it |
| 0 | 21–28 | channel B clip id | player `+0x216`; `FUN_004ccdf0` |
| 0 | 29–31 | untouched by both sides | constant 0 |
| 1 | 0–6 | channel A blend time, hundredths of a second | the crossfade argument |
| 1 | 7–13 | channel B blend time | likewise |
| 1 | 14–20 | a field reaching `+0x1814` | from `FUN_004d6170()`'s low half |
| 1 | 21, 22 | force each channel to restart | suppresses the continue branch |
| 1 | 23, 24 | a further start flag per channel | |
| 1 | 25–29 | flags reaching `+0xd74`, `+0x454`, a test on `+0xdb4`, `+0x1910`, `+0x15b0` | |
| 1 | 30, 31 | call `FUN_005b41b0(0)` and `FUN_005bdfd0(1)` | constant 0 |
| 2 | — | written by nothing, read by nothing | constant 0 |

`FUN_004ccae0` is what settles the clip ids. Per channel it compares the
incoming id against the stored one and, on a mismatch, starts a clip; on a
match it advances the playing one. Comparing an id and starting a clip is not
what an analog axis looks like, and the data agrees from the other side: the
blend fields run 0 to 0.41 and 0 to 0.30 seconds, which is exactly an
animation crossfade, and each demo uses 75 to 92 distinct channel-A ids.

An earlier reading had the `0x3ff`/`0xff` pair as a stick's direction and
magnitude. It was wrong, and it is recorded here because the shape of the data
alone supported it — a 10-bit field spanning 7 to 711 beside an 8-bit field
capping near 100 reads as an angle and a percentage until you find the
consumer.

### The seven-bit field is the rider's state, not buttons

`FUN_004d48d0(dt)` is the **rider state machine**. It switches on `+0x2c` and
copies `+0x2c` to `+0x30` and `+0x34` to `+0x38` as the previous frame's
values — which is where the two "current and previous" pairs in the record
come from. So a replay records the state machine's output, not the player's
hands, and that is why it can be played back without re-simulating anything.

It is the player object: it uses `+0x374` (the rigid body), `+0x454`, `+0xdb4`
and `+0x15b0`, and it *sets* `*(player + 0x15b0) = 1` at the top of every
update — which is exactly the field the packer samples into word 1 bit 29,
observed set in 93% of frames.

Its arms and assigned states are 1, `0xb`, `0xc`, `0x11`, `0x12`, `0x25`,
`0x4a`, `0x57`, `0x58`, `0x59` and `0x5e`:

| state | what the arm does |
| --- | --- |
| `0x11` | **the riding state.** Calls the integrator `FUN_004aefb0`; on entry picks clip `0x13` or `0x14` by `+0xd9c & 4` and zeroes the body's momentum |
| `0x5e` | also calls the integrator; on entry *sets* momentum to `DAT_006e9768..70 × mass` |
| `0x12` | clip `0x10e`; accumulates `+0x200` against a 0.25 s threshold |
| `0x25` | clip `0x113`; on exit sets state `0xc` and `+0x1e0 = 2 × FUN_004b5e80()` |
| `0x58` | clip `0x105` or `0x10e` by `+0x461`; falls through to `0x59` |
| `0x59` | ramps `+0x1960` toward `+0x1964`; exits to `0x11` when `+0x454 == 0` |
| 1, `0xb`, `0xc` | `FUN_004d6620`, with `FUN_004d6380` shared by both |

The three impulse sites `0x4d57ca`, `0x4d59a3` and `0x4d5ab4` are all inside
this function, in the `0x11` and `0x5e` arms, fired when `FUN_004cd070()`
returns true. Each is
`momentum += DAT_006e91e0..e8 × -4.5 × mass` — the same triple-times-mass form
the body's own reading predicts.

**The data confirms it, and bounds it.** The demos' states max out at exactly
87 = `0x57`, 79 and 78, all under 94, and a seven-bit field could not hold
more. The commonest values include 1, `0xb`, `0x11` and `0x4a`, which are arms.
But only **21 to 52% of frames** are in a state the arms above account for,
with 23 to 28 distinct states per demo.

### Which turned out to be the structure, not a gap

`FUN_004d48d0`'s switch is a two-level MSVC jump table and it is **fully
recovered**: a 94-entry byte index table at `0x4d5b5c` selecting among ten
dword targets at `0x4d5b34`, with `index = state - 1`. Nine arms and a default
that is just the epilogue, which reproduces the decompiler case for case. So
**85 of 94 states are no-ops there**, and nothing was hidden.

The reason is that `FUN_004d48d0` is a **secondary** dispatcher. Scanning for
`mov reg, [reg + 0x2c]` followed by `jmp [reg*4 + disp32]` finds **six**
functions switching on that one state variable:

| dispatcher | dword table | byte table | bias | states | arms |
| --- | --- | --- | --- | --- | --- |
| `0x4b0e0a` | `0x4b11c4` | `0x4b11dc` | 0 | 0–16 | 5 |
| `0x4cde0a` | `0x4ce88c` | — | 3 | 3–7 | 4 |
| `0x4ce94c` | `0x4cf404` | `0x4cf418` | 29 | 29–62 | 4 |
| **`0x4cfe6a`** in **`FUN_004cf580`** | `0x4d45e4` | `0x4d46c8` | 2 | 2–95 | **56** |
| `0x4d4958` in `FUN_004d48d0` | `0x4d5b34` | `0x4d5b5c` | 1 | 1–94 | 9 |
| `0x4d61f6` | `0x4d636c` | — | 0 | 0–3 | 3 |

**`FUN_004cf580` is the real rider state machine** — 20.5 KB against
`FUN_004d48d0`'s 4.7 KB, and it owns `0x3d`, the single most common state in
the Bells demo. The demos' hot states distribute across the six: `0x3d`,
`0x14`, `0x18`, `0x1c`, `0x32`, `0x4a`, `0x2` and `0xe` to `FUN_004cf580`;
`0x1d`, `0x2f`, `0x3e` to `0x4ce94c`; 1, 2, 4, `0xe` to `0x4b0e0a`; 4 and 5 to
`0x4cde0a`; 1, `0xb`, `0x11` to `FUN_004d48d0`. `0x4c` and `0x4f` have no arm
in any of the six.

So the rider update is **split across several dispatchers over one shared
state**, and the 21–52% figure was measuring how much of it one function
covers rather than how much of the machine is understood.

One reading error is worth recording with it. Reading the dword table as if it
had 94 entries yields 94 plausible-looking addresses that are really
instruction bytes — the byte index table is what bounds it. A jump table that
decodes without complaining is not a jump table that decoded correctly.

### A test that could not have worked

An earlier reading had the seven-bit field as a button mask, on the evidence
that each bit toggled independently at a frequency between 0.06 and 0.75.

That evidence was worthless, and it is worth saying why: a **dense enum over
1 to 94 produces exactly the same statistic**. Low bits of a dense counter
flip often, high bits rarely, and nothing about the distribution distinguishes
it from seven independent switches. Only finding the consumer could settle it.
The same trap as the `0x3ff`/`0xff` pair reading as a stick — twice in one
session, the shape of the data alone looked like evidence and was not.

**No physical control has been found yet.** The state machine is downstream of
input, so the controller is read somewhere this document has not reached.

**The rider samples** are 80 bytes, twenty floats. The interpolator
`FUN_004eb420(a, b, out, t)` lerps most of the record componentwise but hands
**two four-float groups**, at floats 6 and 10, to a different routine — a
slerp, which only makes sense for quaternions. Independently, every one of
those groups in every shipped record has norm within `1.2e-6` of 1.

| floats | what | how it is known |
| --- | --- | --- |
| 0..3 | a position | built into a transform with floats 6..10 |
| 3..6 | a second position | built into a transform with floats 10..14 |
| 6..10 | a unit quaternion | slerped, and unit to 1.2e-6 |
| 10..14 | a second unit quaternion | likewise |
| 14 | the wave's phase rate | equals the track's derivative, every record |
| 15, 16 | two scalars | stored beside float 14 on the player |
| 17..20 | a velocity | written to the player's motion sub-object |

`FUN_004eb2f0(player)` is the assignment. It builds a transform from
*(position, quaternion, unit scale)* twice — from floats 0 and 6, and from
floats 3 and 10 — and sets each on a **different rigged node** of the player.
Floats 14, 15 and 16 go to three adjacent player fields; floats 17..20 to the
player's motion sub-object.

That settles something measurement alone could not. The two positions keep a
constant separation of **0.6192** whose *direction* varies freely, including in
both quaternions' own body frames — so they are not two fixed points on one
rigid body, but two independently oriented nodes a fixed distance apart, which
is what a surfer and a board are.

Floats 15 and 16 sit mostly in 0..10 and are uncorrelated with each other and
with speed. Not attributed beyond where they are stored.

One detail worth keeping: before interpolating a position, playback tests
whether the two samples differ by more than **10.0** on any axis and snaps if
so. A replay does not smooth across a teleport.

### What the demos prove about the wave

Float 14 equals the wave track's derivative at the matching frame in **100% of
records in all three files** — two arrays the writer fills separately,
agreeing. And that derivative is a clean, structured quantity: it eases up
from rest over five seconds and then holds dead flat for the remaining 70 to
90.

Its ceiling is **10.0** on Mundaka Cloudy and **12.0** on Pipeline 2 and
Bells. Sweeping all 139 columns of `WAVEDATA.DAT` against the row each beach's
`.BEACH` names leaves exactly two reading 10, 12, 12 — slots 4 and 6 — and
`OPENSEA`, the flat-water entry whose oscillator amplitudes are also zero,
reads **0** there. Across the table the values run 0, 5, 5.5, 8, 10, 11, 12,
14, 16, 30: Sebastian's pier 5.5, Teahupoo 12, Mavericks 14, the developer
entry `test_big_wave` 30.

That is where the data ran out and the disassembly took over. **The game names
these itself.** `FUN_005baa60` registers the wave's globals on a debug menu
with `FUN_004eebf0(label, &global, -50.0, 50.0, 1.0)`, and the inline label
block at `0x684b40` reads

```
StaticWave, ShowRegions, ShowGridLines, SpeedZ, SpeedX, Shadows,
RestartWave, ReloadWave, ProfileYBias, ProfileIndex, PrintInfo, OneWave
```

`0x6842bc`, which `FUN_005bba60` loads from **slot 6**, gets `SpeedZ`.
`0x6842c0`, from **slot 7**, gets `SpeedX`. So slots 6 and 7 are the wave's
velocity, slots 4 and 5 are a bit-identical duplicate read by other code
(`0x4b8960`, `0x4b8970`, three sites around `0x515825`), and the pair is a 2D
velocity rather than a range — `SpeedX` is `-7` on every beach.

`FUN_005beac0` then writes the velocity from the wave's phase:

```
phase 0, building:  v = base * p * (1 + ease * (1 - p))
phase 1, standing:  v = base
phase 2, closing:   v = base * (1 - p)
```

with `ease` from slots 8 and 9, and `p` the progress through a phase whose
building and closing durations are the 5.0 at `_DAT_006841bc` and
`_DAT_006841c0` that section 4c already recovered.

### The check

Take `SpeedZ` and the ease from `WAVEDATA.DAT`, the 5.0 from the binary, and
the formula from `FUN_005beac0`. Evaluate it against the wave channel recorded
in the demos. Three sources, none of which had a hand in the others:

| beach | `SpeedZ` | ease | predicted slope at t=0 | measured |
| --- | --- | --- | --- | --- |
| Mundaka Cloudy | 10 | 1.0 | 4.00 | 3.98 |
| Pipeline 2 | 12 | 0.7 | 4.08 | 4.06 |
| Bells | 12 | 0.5 | 3.60 | 3.51 |

Over the whole five-second build the **mean error is 0.017 to 0.024** — under
0.2% of `SpeedZ` — and the standing phase holds flat to 0.1. Dropping the ease
term multiplies the mean error by about seventy. The sign of the rate differs
between beaches, which is the shape of a wave that can break either way, and
`FUN_005bbb30` takes exactly that sign from `DAT_00952a20`, the flag this
document previously listed as unattributed.

`the_wave_velocity_formula_reproduces_the_demos` in the corpus tests is this
comparison, so it cannot quietly stop being true.

### What is still open

- **`FUN_004cf580`'s 56 arms**, which are the bulk of the rider update.
- **The sub-state's five values**, 2 and 4 to 7.
- **Floats 15 and 16** of a rider sample.
- **The second player's arrays.** The writer emits them only when a flag that
  is not in the file is set, and no shipped demo has them: `alt_samples` is
  non-zero in all three but is not `frames / 8`, so it is stale rather than
  describing data that is present.
- **The grid-unit scaling.** `FUN_005bbb30` also forms
  `kz = ±slot2 / (x_last - x_first)` and `kx = slot3 / (0x6840c0 - 0x6840bc)`
  and stores `SpeedZ * kz`, `SpeedX * kx`. The demos pin down the *unscaled*
  quantity — the ease table above only fits the raw figure — so what consumes
  the scaled pair is not settled.
- **No handling constants.** Sweeping all eight shipped `.DAT` tables keyed by
  both surfer id and board id finds no column reproducing the three demos'
  ceilings. The ceiling is a wave property, not a rider one.

## 8b. The rider: what is recovered so far

Hunting the board physics. The integrator is **not found yet**; this records
what the search did turn up, including two things that close older questions.

### The region plane's consumer — found

`docs` has listed this as unidentified since the `.WAVE` work. The
closest-point solver `FUN_005c0cd0` takes a request record whose flags select
its outputs, and **bit 6 reads the region plane**: it indexes
`PTR_DAT_006840f4 + ((row + 0x80) * 0x10 + col) * 4`, which is byte offset
`0x2000 + row*0x40 + col*4` — the `region` values at `+0x2000` in the wave
slot. So a region id is what you get back when you ask where a point sits on
the wave, and it is **overridden with `0xf` or `0x10` when the point is near
the breaking line**. It is a surface classification for whatever is touching
the water.

### Projecting a point onto the wave

`FUN_005c0cd0` is a closest-point solver: Newton's method on `d(dist²)/drow`,
stepping `row += -num/den` with `num = 2(dy·y' + dz·z')`, falling back to a
signed step halving from `DAT_0090ccb0 = 0.56` when Newton misbehaves. It
converges at `|step| < 0.0002` with an iteration cap of `DAT_0068455c = 25`,
raised by 25 on a retry.

`FUN_005b6230` uses it to compute **how far a point is above the water**,
storing the height per entity and setting a contact flag when it falls below
`_DAT_0068402c` = **0.2**. Its caller is the audio update, so that particular
copy drives wave sound rather than motion — but the test itself is the
engine's definition of touching the water, and 0.2 is a real recovered
number.

### Three contact points

`FUN_005acd90` snaps the board's **nose, middle and tail** to the wave every
frame. Its callers are both spray functions, so this is emission geometry
rather than a physics constraint — but it is still the engine's own account
of how a board meets a wave, and the viewer now orients the board through
three points for that reason: a single point and a normal cannot show a nose
lifting over a steepening face.

### Where the tuning lives, and where it does not

- **`SURFERDATA.DAT`** (`SYSTEM.ST2`, 14 rows, format `sssssssddddddddssdddsd`
  at `0x677508`) holds four **integer ratings** per surfer — Kelly Slater
  `9, 12, 12, 9`, the unlockable Tiki God a maxed `14, 14, 14, 14`. Integers
  on a 14-point scale, so they scale constants held elsewhere rather than
  being physics values themselves.
- **`BEACHDATA.DAT`** (`SYSTEM.ST2`, 25 rows, **88 fields**) is the much
  richer table: seven names then 64 floats and ints per beach. Two of its
  name columns are constants, `BOTTOM` and `BOTTOM_WALL` — the same
  underwater set this document identifies in 5a, which is a pleasing
  cross-check that the table is what it looks like. Several numeric columns
  are **identical across all 25 beaches**, which is the signature of engine
  constants parked in a per-beach table.
- **`.ENT` does not carry rider physics.** The engine's property-name table
  at `0x65dbb8` includes `GRAVITY`, `GRAVITY_MULTIPLIER`, `MASS`,
  `BOUNCE_FACTOR`, `SLIDE_FACTOR`, `MAX_TURN_RATE` and `AI_RUN_SPEED`, but
  searching all 432 shipped `.ENT` payloads for every one of them gives
  **zero hits**. They belong to the generic NGL engine, shared with
  Treyarch's other titles, and KSPS's entities do not set them. A negative
  result, and worth recording so nobody searches twice.

### Where the rider's state lives — found, through the replays

The velocity integrator is still not found, but the **state it writes to** now
is, and from an unexpected direction: replay playback has to put a recorded
rider back together, so it names the fields. `FUN_004eb2f0(player)` (see 8a)
reaches the player as `*(DAT_006ee5d0 + 0x140 + player*4)` and then:

- builds a transform from *(position, quaternion, unit scale)* and pushes it
  through vtable slot `+0x1c` on `player + 8`, and a second one on
  `player + 0xe18` — the **two rigged nodes**, surfer and board;
- stores the wave's phase rate and two further scalars at `player + 0xd54`,
  `+0xd58`, `+0xd5c`;
- stores the velocity at `(player + 0x374) + 0x6c`, `+0x70`, `+0x74`.

So `player + 0x374` is the rider's motion sub-object and `+0x6c..0x74` its
velocity. An integrator writes there, which is a much tighter place to look
than "somewhere that touches the wave".

The recorder is the mirror: `FUN_004eb1a0(player)` is called from
`FUN_004ed290` exactly when `(frame & 3) == 0`, and reads the same twenty
floats *out* of the live surfer. Whatever it reads is, by construction, the
state the engine considers to define a rider.

### Leads closed

Three plausible-looking leads turned out to be nothing, and are recorded so
they are not followed twice.

- **The constant pool at `0x66a134` is camera tuning.** All 105 references to
  `0x66a134`..`0x66a250` lie in `0x4e1000`..`0x4e8fff`, a module whose strings
  are `camera`, `camera_dummy`, `target`, `fade`, `BIP01 HEAD`,
  `BIP01 PELVIS` and the nineteen `<beach>_flyby.ANIM` paths. The `0.3` and
  `0.2` are the fraction of positional error a camera keeps as lag when it
  cuts; the surrounding code is a critically-damped smooth-damp clamping `dt`
  to `[0.014, 0.1]` with `4·√3`. `FUN_004ca6e0` constructs the eighteen
  cameras — `BEACH_CAM`, `AUTO_CAM`, `BIG_WAVE_CAM`, `LOOK_BACK_CAM`,
  `SHOULDER_CAM`, `FLYBY_CAM`, `WIPEOUT_CAM`, `FOLLOW_CAM`, `BUOY_CAM`,
  `DUCKDIVE_CAM`, `FPS_CAM`, `PHOTO_CAM` and the rest.
- **The `12.0` cluster at `0x4adc34` is a defaults initialiser.** Forty-odd
  immediate float stores into a fresh object, no comparison and no arithmetic;
  the only float operation in the function is a normalise of `(0,0,0)` behind
  a test that never passes. The whole span `0x4ad000`..`0x4ae400` contains no
  speed clamp.
- **`SURFER` is an AI locomotion type, not the player.** `FUN_00405600`
  strcmps `"surfer"` and builds `FUN_004c36a0` with vtable `0x633838`, which
  overrides six slots and is otherwise a stub. Relatedly, the `MS_` animation
  prefix is **Misc Surfer** — `SURFERDATA.DAT` row 9 is literally
  `MiscSurfer | … | MS` — so `MS_WIP_FALL_*` are background surfers wiping
  out, not the player.

### The body, and the integrator — found

`*(player + 0x374)` is a **rigid body**. `FUN_004aefb0` opens by taking
`1.0 / *(float *)body` and multiplying the triple at `+0x6c` by it to get a
velocity, which makes `+0x00` the **mass** and `+0x6c..+0x74` **momentum**
rather than velocity.

The mass is **1.0 exactly**. It was a measurement first: regressing the
recorded triple against a finite difference of the recorded positions gives a
scale of 0.9866 to 1.0199 on `REPLAY8`, the one demo whose frame pacing is
clean (1.006 keys per frame, against 1.55 and 1.48 for the other two, which is
why those give about 0.57 and cannot be used). Then `FUN_004adb50` — slot 4 of
the motion object's vtable at `0x6335ec` — turned out to store `0x3f800000`
into the body's `+0x00` outright. The two agreeing is worth as much as either:
unit mass is why the data alone could never distinguish momentum from
velocity, and why reading the code was necessary.

That same function is the `0x4adc34` block this document earlier recorded as an
unattributed defaults initialiser. It is a method on `player + 0x36c`, so the
block **is** rider tuning — 21 float immediates from `+0x34` to `+0xd4`, now in
`ksps_formats::rider::MOTION_DEFAULTS` with nothing claimed about the individual
fields. The earlier negative was right that the `12.0`s are not a clamp and
wrong to leave the block unowned.

The integrator is in the same function's `state == 7` branch, and it is
**explicit Euler on velocity**:

```
inv = 1 / mass
dv  = dt * 20.0 * DAT_006682cc * amount      // 0x6682cc = 2.0, so a = 40*amount
v   = inv * momentum_z  ±dv                  // '-' when dir == 5, else '+'
momentum_z = mass * v
```

Three things there are choices a reimplementation has to match rather than
guess: it converts momentum out and back (a no-op at unit mass, kept because
it is not at any other); the ordering is explicit rather than semi-implicit;
and it touches **one axis** and does not touch position, so it is a force
stage and not a full step.

### What steers, and in what units

`FUN_004aefb0`, read end to end, **rotates the body matrix directly**. The rate
lives at `+0xa6c` in degrees a second, and the two terms this document
previously summed are alternative branches:

```
if |rate| >= 50:  rate  = 2000 * e0 * factor * k * amount / 60     // snap
else:             rate += 300 * amount * dt                       // ramp

rate = clamp(rate, ±21 * k * e0)
if |turned| < 8.2 and *(this+0xa48) in {5, 11, 12}:  rate *= 1.3

angle = dt * rate * π/180
rotate(axis at 0x6e7030, angle); compose with body+0x2c; write all four rows
turned += angle            // +0xa58; +0xa54 takes |angle|
```

`k` is the speed gain — 1.5 once `|v| * 0.3 > 1.5`, i.e. above a speed of 5,
and 1.0 below, except in states 4 and 5 where it is 1.35. State `0x12` is a
separate spin path with its own limit, `FUN_004c8d20(2) * e0 * 30`, ramping at
`875 * amount * dt`; that is where the demos' 830–970 °/s extremes come from.

Three corrections to what this document said before:

- **The rate is per second, not per frame.** `+0xa58` accumulates the applied
  angles and is compared against `0x6682dc = 8.2`; 8.2 radians is 470° of
  accumulated spin, which is a sensible thing to notice, where 8.2 of anything
  per frame is not.
- **`+0xe0` is 11.0**, stored as an immediate at `0x4adcfe` by the same
  initialiser as the rest of the motion block. It was carried as unrecovered.
  With it the clamp is 231 °/s at unity gain, 346 at 1.5 and 450 with the
  bonus — above every recorded median (173–293) and below every recorded
  maximum. Under the per-frame reading the clamp was 1260 °/s, above even the
  fastest turn in any demo, so it never bit at all.
- **The 300 ramp and the 2000 expression do not combine.** The ramp runs only
  to the 50 threshold — a sixth of a second — and then the snap branch jumps
  the rate from 50 to 220 °/s in a single frame. That is the steering's feel.

Full lock saturates the clamp, but only just: the rate at full input is
`2000 * factor / 60` against a clamp of `21`, so the two cross at a `factor` of
0.63. The image's default is 0.6, which reaches 95% and never clamps; every
shipped beach carries 0.64 or more, which does.

### Which way the rider turns

The break-direction flag negates the control input. The thrust branch opens
with

```
if (*(int *)(0x6e9910 + level * 532) == 0)  amount = -amount;
```

on the same dword `DAT_00952a20` is set from — column 7 of `BEACHDATA.DAT`,
which is which way the wave breaks. The same flag picks `±1` for a lateral
offset added to the body's position at `0x4b0163`. So the handedness finding
and the steering finding are the same flag, and the sign of the control is
which way the wave breaks.

### The momentum integrator — found at last

Four earlier searches for a `position += velocity * dt` came up empty, and
rightly: the engine does not integrate position. But it does integrate
**momentum**, and that is in the function at `0x4b2250`, which the state arms
call with a direction code — from `0x4afa71` inside `FUN_004aefb0`, from
`0x4cf737` in the 56-arm dispatcher and from `0x4d5608` in the secondary one.

One arm of its direction-code switch reads, at `0x4b332e`–`0x4b3474`:

```
m = body + 0x6c                                  // the momentum triple
m += dir * DAT_006682bc * amount                 // 0x6682bc = 4.0

if (m · dir) > DAT_006682b8:                     // 0x6682b8 = 4.0
    m -= dir * (m · dir)                         // remove the component
    m += dir * DAT_006682b8                      // and put back exactly 4.0
```

So there **is** an explicit speed limit, which this document previously said
there was not — but it is a cap on the component **along the steering
direction**, not on `|v|`, which is why no clamp on `|v|` and no term in `-v`
ever turned up. Motion across that direction is unlimited, and the emergent
limit the demos measure is the sum of the two.

### What the rider moves along — and one unresolved tension

`FUN_004b50e0` sets its direction `+0xc` from `+0xf8` through `FUN_0059a1c0`,
which is a row-vector-times-matrix multiply against the body matrix —
`out[j] = Σᵢ v[i] · M[i][j]` at a stride of 0x10. That is the same row-vector
convention the quaternion work arrived at independently.

What `+0xf8` *is* remains open, and the two readings conflict:

- In `FUN_004b50e0` it is transformed by the body matrix, which makes it a
  **body-local** axis and `+0xc` the world direction momentum is assigned
  along.
- In the integrator above it is added **straight to world momentum** with no
  matrix anywhere, which makes it already world-space.

Both are on the same object — `[esi+8]` and `[ebp+8]` are the same rigid body
in both — so one of the two readings is wrong, or the field is reinterpreted
between them. It is recorded here unresolved rather than guessed at; this is
the fourth time in this effort that something decoded cleanly and still did not
mean what it looked like.

`+0xf8` has no writer anywhere in `0x4a0000`–`0x4e0000`: every candidate found
by sweeping for stores to that displacement is either `esp`-relative stack or
belongs to an unrelated class in `0x5xxxxx`. Like `0x6e9768` it arrives by
block copy, so neither reading can be settled by finding its producer.

That also closes a data question negatively. If the momentum were
`+0xf8 · M · speed` with `+0xf8` constant, the demos could solve for it:
invert each recorded orientation against each recorded momentum and the answer
would be the same vector every time. It is not — the mean cosine is 0.06,
which is no better than random. The demos' quaternions are animation node
transforms, not the rigid body's matrix, which is consistent with the two
recorded nodes not being rigidly related to each other either.

That also closes a data question negatively. If the momentum were
`+0xf8 · M · speed` with `+0xf8` constant, the demos could solve for it:
invert each recorded orientation against each recorded momentum and the answer
would be the same vector every time. It is not — the mean cosine is 0.06,
which is no better than random. The demos' quaternions are animation node
transforms, not the rigid body's matrix, which is consistent with the two
recorded nodes not being rigidly related to each other either.

### The handling constants

A contiguous block, now swept slot by slot for references, so a blank reader
below means **nothing in `.text` reads it**:

| address | value | reader | | address | value | reader |
| --- | --- | --- | --- | --- | --- | --- |
| `0x668298` | 1.0 | `0x4b2819` | | `0x6682c4` | 0.5 | `0x4b5355` |
| `0x66829c` | 20 | `0x4b2834` | | `0x6682c8` | 2000 | `0x4af5a9` |
| `0x6682a0` | 0.4 | — | | `0x6682cc` | 2.0 | `0x4af03a` |
| `0x6682a4` | 0.1 ◂ | `0x4b3a08` | | `0x6682d0` | 0.35 | `0x4aef34` |
| `0x6682a8` | 4.0 ◂ | `0x4b32f2` | | `0x6682d4` | 100 | `0x4af465` |
| `0x6682ac` | 2.5 ◂ | `0x4b3b04` | | `0x6682d8` | 50 | `0x4af3d8` |
| `0x6682b0` | 300 | `0x4af46d` | | `0x6682dc` | 8.2 | `0x4af435` |
| `0x6682b4` | 15 | `0x4b35f0` | | `0x6682e0` | 4.0 | `0x4afc92` |
| `0x6682b8` | 4.0 | `0x4b33c3` | | `0x6682e4` | 1.0 | `0x4af9f3` |
| `0x6682bc` | 4.0 | `0x4b332e` | | `0x66a270` | 1.0 ◂ | `0x4b3c8c` |
| `0x6682c0` | 0.6 | `0x4b534f` | | `0x66a274` | 0.6 ◂ | `0x4af5b5` |

Most of it is now attributed. `0x6682c8`, `0x6682b0`, `0x6682d4`, `0x6682d8`,
`0x6682dc` and `0x66a274` are the turn; `0x6682cc` is the thrust; `0x6682bc`
and `0x6682b8` are the integrator, above. `0x6682a0` is dead.

Note that the earlier version of this table was misaligned by a slot in my
working notes — `0x6682b4` is 15 and 2000 is at `0x6682c8`. The table above and
`ksps_formats::rider::HANDLING_DEFAULTS` were already right; the error was only
in prose elsewhere.

### The five per-beach constants are BEACHDATA columns 14–19

◂ marks the five `FUN_004add10` overwrites per level, and that function settles
where they come from:

```
i = *(DAT_0071bff4 + 0x268)                           // the level
0x6682a4 = *(float *)(0x6e9910 + i * 532 + 0x1c)
0x6682a8 = *(float *)(0x6e9910 + i * 532 + 0x20)
0x6682ac = *(float *)(0x6e9910 + i * 532 + 0x24)
0x66a270 = *(float *)(0x6e9910 + i * 532 + 0x2c)
0x66a274 = *(float *)(0x6e9910 + i * 532 + 0x30)
```

`0x6e9910 + 532 * level` is the same table whose first dword `FUN_005bafcb`
turns into the break-direction flag, so the record is a parsed `BEACHDATA.DAT`
row — and the record's layout can be pinned, which gives the columns.

**The layout is `record dword k = column 7 + k`.** The seven leading `%[^,]`
strings are parsed and not kept, and every stored field is four bytes whether
the format calls it `%d`, `%f` or `%x`. That is measured rather than assumed:
an x87 instruction reading a field proves the field is a float and a `cmp`
proves it is an int, while the format string declares its own type for all 88
columns. Sweeping `.text` for references into the first record's address range
yields 16 offsets whose type the instruction fixes, and at this alignment **all
16 agree**; every other alignment from 0 to 15 mismatches at least four. (41
further offsets are reached only by `mov`, which carries no type — a block copy
moves floats with integer instructions — so they are not evidence either way.)

So the five are columns **14, 15, 16, 18 and 19**, all `%f` as they must be.
Three checks against the shipped table, which had no part in that argument:

- Column 19 is the turn factor, and it is **negative on all 25 beaches**
  (−0.64, or −0.93 at Sebastian Inlet). Negative is right rather than odd: the
  input is already negated by handedness before it reaches the turn.
- `2000 * |column 19| / 60 ≥ 21` on every beach, so **full lock saturates the
  clamp everywhere** — and only just, the minimum being 1.016 of it.
- Each break's variants — Bells and Bells at night, Mundaka and Mundaka
  Cloudy, Teahupoo and its night and evening versions, G-Land and Kirra — carry
  **identical** values in all five columns while 31 to 39 other numeric columns
  differ. The rider's feel travels with the break, not the conditions.

The corpus test `the_handling_columns_travel_with_the_break` asserts all three.

### What is still missing

### There is no gravity term; the speed limit is on one axis

The first is a negative and a finding. The second **was** recorded here as a
negative and has since been corrected: see the integrator above, which pins
the momentum's component along the steering direction to 4.0. What was true
and remains true is the narrower claim — there is no clamp on `|v|`, no term
in `-v`, and no top speed in any shipped `.DAT` keyed by surfer or board. The
mistake was reading that as "no speed limit" rather than "not that kind of
speed limit".

**Gravity.** The global triple at `0x6e91e0` that `0x4d5785` scales by `-4.5`
is not a gravity vector: it has 113, 59 and 61 writers across
`0x4a9e72`..`0x4be68b`, so it is general-purpose scratch. No dedicated gravity
constant is in `0x4af000`..`0x4af740`. What the engine does instead is
`FUN_004af8d0`, a set of **state-gated one-shots** on the body's velocity,
gated on `*(int *)(*(this + 0x9c0) + 0x2c)`:

| state | effect |
| --- | --- |
| `0x58`, `this[0xf5] == 0` | `z = -3.5`, `y = +3.5`, `x *= 0.5` |
| `0x12`, dot ≤ 0.93 or `FUN_004b2250()` false | `x -= 0.28 * this[0x9e8]`, `z = 0`, `y += 20.0`, `y = FUN_004c8d20(0) * y * 0.59`, `x *= 0.85`, then re-orthogonalise preserving `\|v\|` |
| `0x12`, otherwise | the same but `y += 25.0`, then `z = -4.5` |
| fallthrough, `this + 0x9a8` in {1, 2} or `this[0xf4]` | `y += 12.0`, `z -= 4.5`, `y *= 0.8` |
| fallthrough, `this[0xf5] == 0`, with a state or up-dot test | add a rotated `(0, 7.5, 0)`; else `y = 9.5`, `z = -1.4`; then `z = min(z, 0)`, `y *= 0.75` |
| fallthrough, `this[0xf5] != 0` | `z *= 0.65`, `y += DAT_006ecee0`, `z += -2.5`, `z = min(z, 0)`, then `y` into `[0.9, 5.0]`, `x *= 0.6` |

**None of these is scaled by `dt`**, and they are in units of 12 to 25, which
is velocity-sized — independent support for the mass being 1, arrived at before
the `1.0` store was found.

**The speed limit.** No clamp on `|v|` and no term proportional to `-v` exists
anywhere read so far, and the rider's top speed is not in any shipped `.DAT`
table keyed by surfer or board — all eight were swept, by both keys. What
exists is thrust at `40 * amount` against the decays above —
`x *= 0.5 / 0.6 / 0.85`, `y *= 0.59 / 0.75 / 0.8`, `z *= 0.65` — the
`z = min(z, 0)` clamps, and a single `-0.28 * this[0x9e8]` term. So the limit
is **emergent**, and a reimplementation reaching for a `top_speed` constant is
reaching for something the original does not have.

### The rider's frame, read in full

`FUN_004b50e0(dt)` is the per-frame update on the motion object
(`player + 0x36c`). Reading it settles what the rest of this section had only
bounded:

1. A direction at `+0xc` is rebuilt from `+0xf8` through a rotation.
2. **The body's own position is the query point** — `FUN_00406ba0` copies
   `body + 0x20` into the request record. The rider projects *itself* onto the
   wave.
3. The solver's search scale is `1 + |movement since last frame|`, from the
   previous solved point at `+0x990..+0x998`. (That is the `fsqrt`-then-`+1.0`
   this document earlier left murky.)
4. `FUN_005c25d0` solves the closest point on the wave.
5. If the solved x falls inside a range table at `DAT_0090cd38`,
   `FUN_005c22b0` replaces it with the **marker-1 line's** point.
6. The 540-byte query record at `+0x338` is copied to `+0x11c`, so that is the
   previous frame's.
7. `+0xa84` decays by `0.6 * DAT_006682c4 * dt`, is capped at **7.0**, and the
   momentum is then **assigned**: `momentum = direction * +0xa84 * mass`, plus
   a perpendicular correction built from how far the target moved.
8. The body's matrix and position are mirrored into the scene node.
9. **`body + 0x20` is assigned the solved point.**

Step 9 sharpens the reading below rather than overturning it: the dominant
path does not spring the rider toward the wave, **it places them on it**. The
4.0-per-second approach is a separate path behind two flags, an adjustment
layered on placement.

Step 7 matters nearly as much. The momentum is assigned from a direction and a
decaying scalar, not accumulated from forces — so the rider's velocity is an
*output* of where the wave put them, which is why no integrator was ever going
to turn up, and why the 7.0 cap is not a speed limit (the demos reach 30).

What steers is now the open question. The query point is the body's own
position, so steering must enter through the direction at `+0xc`/`+0xf8` or
through `+0xa84`, and neither has been traced to an input.

### The board is a point constrained to the wave

This is the answer, and it was reached by failing to find something. Four
independent searches for a `position += velocity * dt` came back empty:
(1) x87 writes to the body's `+0x20` co-located with reads of `+0x6c` — 58 and
61 sites, none co-located; (2) the same for a matrix's translation row `+0x3c`
— 49 sites, none; (3) a `lea` of `+0x6c/+0x70/+0x74` or `+0x3c` followed within
twelve instructions by any of the five vector helpers — 124 leas, four hits,
all plain copies; (4) a whole-image scan, `0x401000`–`0x62e000`, for any
reference to both `{+0x6c, +0x70, +0x74}` and `{+0x20, +0x24, +0x28}` on the
same base register within `0x200` bytes — 169 clusters, nine with float
arithmetic on both sides, none an integrator. SIMD and fixed-point are excluded
outright: this build is pure x87.

There is no integrator because the rider is not integrated. At `0x4b5e17`:

```
body.position.x -= (body.position.x - target.x) * dt * 4.0
body.position.y -= 0.0                       // DAT_0062e2b0, a deliberate no-op
body.position.z -= (body.position.z - target.z) * dt * 4.0
```

a linearised approach at **4.0 per second**, with no velocity term. The gain is
`FUN_004b5d40`'s second parameter, threaded down the motion chain in the
position every other function in it takes `dt`. At a 1/60 tick the step is 6.7%
of the gap, a **time constant of 0.25 seconds** — the board is always about a
quarter-second behind the wave, and that lag is most of how the ride reads.

The y line is a no-op the compiler kept as a multiply by zero, which is the
point: **vertical position is not sprung at all.** It comes entirely from the
state-gated one-shots above. The two halves of the motion model are separate —
x and z sprung to the wave, y driven by events.

`FUN_004af8d0` differences the same pair and sets a flag when the squared
distance falls below `0x6682e0 = 4`; that flag is one of the two gates the
constraint itself requires, so the spring only runs once the board has reached
its target at least once.

And the target, at `player + 0x36c + 0xa88`, is a **point on the wave
surface**. It has exactly one direct store, a zero-init at `0x4ad9f4`; every
real write is through the output argument of `FUN_005c22b0`, at `0x4b52cc`,
`0x4b5312` and `0x4b2bdf`. That function binary-searches a knot array,
evaluates `((D*dt + C)*dt + B)*dt + A` — the same cubic layout as the spline
fitter in section 4c — and calls `FUN_005c1c60`, the 128-float surface
evaluator from section 4c's surface query.

So the chain is **input → turn rate → orientation → query point → surface
target → position**, and the momentum at `body + 0x6c` does not move the
rider. It is a faithful record of the motion — the demos show it equals each
node's frame-to-frame velocity to within 2% — but the position does not come
from it.

The consequence for a reimplementation is the largest single thing this
document contains: **matching how this game feels means matching the target
computation and the gain, not tuning an integrator.** A board that is
integrated and then pushed around by forces will not feel like this one
however carefully the forces are chosen.

### What is still missing

### Which way a wave breaks: `BEACHDATA.DAT` column 7

Unattributed since the `.WAVE` work, and now closed by three things that had
nothing to do with each other.

**The code.** `DAT_00952a20` has exactly one writer in the whole image,
`FUN_005bafcb`:

```
i = *(DAT_0071bff4 + 0x268)                       // the level
DAT_00952a20 = *(u32 *)(0x6e9910 + i * 532) != 0
```

That table is filled at run time, so the column behind it had to be found from
elsewhere.

**The demos.** Reconstructing the wave under each recorded rider and counting
how often they end up buried in it discriminates the two cases: Bells reads
3.9% buried as recorded against 1.9% mirrored, Pipeline 4.5% against 22.3% —
opposite answers, so it is per-beach. Column 7 reads 1 for Bells and 0 for
Pipeline.

**The real world.** Nineteen of the 25 beaches are real surf breaks whose
handedness is a matter of record, and **column 7 matches all nineteen**:

| left, column 7 = 0 | right, column 7 = 1 |
| --- | --- |
| Pipeline, Mundaka, Mundaka2, G-Land, G-Land2, Teahupoo, Tea Night, Tea Eve | Bells, Bells Night, Jaws, Jaws Big, Kirra, Kirra2, Mavericks, Mav Big, Trestles, Currens Point, Jefferson Bay |

Two other columns, 40 and 42, are also boolean and also fit the three
demo-measured beaches; both match the real world on 11 of 19, which is chance.
That is what makes column 7 the answer rather than a candidate.

The viewer now mirrors each beach accordingly. It had `mirrored: false`
hardcoded, so until now every right-hander was drawn backwards.

### The marker-1 planes are the rider's line

An item open since the `.WAVE` work, closed from the far end. `FUN_005c22b0`,
which computes the point the rider is pulled toward, binary-searches
`DAT_00949078` with count `DAT_0092c654` and Horners `0x951178`, `0x9511b8`,
`0x9511f8` and `0x951238` — the **marker-1 spline**, the same tables `0x5bc72b`
fits. So the curve the authors drew through each `.WAVE`'s marker plane is
what holds a surfer on the wave.

That reading makes a prediction, and the corpus test
`the_marker_path_is_a_line_on_the_wave` checks it: across all 27 shipped
waves, the fitted z at any crest position must land inside the face at that
position, because a ride line off the wave would be meaningless. It does, at
every one of 567 probes.

### What is still missing

- **Where the query position comes from.** `FUN_005c22b0`'s first two
  arguments are not vectors but **540-byte query records** at
  `player + 0x36c + 0x338` and `+0x554` — adjacent, since
  `0x338 + 0x21c = 0x554` exactly — copied wholesale with `rep movsd`. What
  builds one, and whether it reads the body's orientation matrix at `+0x2c`,
  is the one arrow in the chain still unread.
- **`FUN_005c25d0`**, the solver wrapper, is read: it bounds-tests the query
  against the crest's `x[0]`/`x[last]` (`DAT_006840b4`/`b8`) and matching z
  bounds (`DAT_006840bc`/`c0`), falls back to an open-water branch with region
  id 4 when outside, and builds the solver's flag word from which output slots
  the caller supplied — confirming this document's **slope** (`0x20`) and
  **region id** (`0x40`) bits from the requester's side. The rider never asks
  for `0x100`. What it projects is a stack local whose x and z are filled in
  earlier, so that remains open.
- **`FUN_004cf580`'s 56 arms** beyond the two read.
- **The `+0xe0` turn gain**, and what puts the body in state 7, 4, 5 or `0x12`.
- **`0x4a6a58` / `0x4a6c1b`**, the one cluster from the whole-image scan with
  float arithmetic on both the position and velocity offsets that has not been
  opened.

## 8c. `GLOBALTEXT.DAT` — the game's own control scheme

What reads the controller has not been found in the binary, and the one field
that looked like a button mask turned out to be the rider's state id (8a). But
the game describes its own controls in its tutorial text, and that text ships.

`GLOBALTEXT.DAT` writes buttons as `@` placeholders the front end substitutes
a glyph for. Six codes appear: `@T` 38 times, `@C` 19, `@S` 18, `@X` 18, and
`@A` and `@B` three each. The English lines say what each one does:

```
PADDLE BY HOLDING UP ON THE CONTROLLER.  WHEN THE WAVE BEGINS TO LIFT YOU UP,
  TAP @T TO STAND UP.
CARVING WILL INCREASE YOUR SPEED.  TO CARVE HOLD DOWN @S AND TURN LEFT OR
  RIGHT UNTIL YOU PERFORM A CARVE.
TO MAKE AN AGGRESSIVE TIGHT TURN HOLD DOWN @C AND TURN LEFT OR RIGHT UNTIL
  YOU PERFORM A GRAB TURN.
TO MAKE THE TIGHTEST TURN POSSIBLE, HOLD DOWN @T AND TURN LEFT OR RIGHT UNTIL
  YOU ARE CREDITED FOR A TAIL SLIDE.
HOLD DOWN @X AND POINT THE NOSE OF YOUR BOARD UP THE FACE OF THE WAVE.
  RELEASE @X AT THE LIP OF THE WAVE.
HOLD UP OR @X TO GAIN SPEED.  THIS WILL GET YOU OUT OF THE TUBE.
PRESS A DIRECTION AND @T TO DO A TUBE TRICK.  HOLD @T DOWN FOR MORE POINTS.
RIDE ALONG THE LIP OF THE WAVE AND PRESS THEN RELEASE @T.   (a floater)
LAUNCH INTO THE AIR AND HOLD ANY DIRECTION AND @C.
LAUNCH INTO THE AIR AND HOLD ANY DIAGONAL DIRECTION AND @S. (a flip)
DOUBLE TAP @C ON THE FACE OF THE WAVE TO DO A TAIL CHUCK.
DOUBLE TAP @T ON THE MIDDLE OF THE WAVE TO DO A REVERT CUTBACK.
DOUBLE TAP @S WHEN YOU REACH THE LIP TO PERFORM A SNAP TURN.
```

So, collected:

| code | hold | double tap | in the air |
| --- | --- | --- | --- |
| `@X` | gain speed; hold to launch, release at the lip | | |
| `@S` | carve | snap turn | flip, with a diagonal |
| `@C` | grab turn, "aggressive" | tail chuck | air trick, any direction |
| `@T` | tail slide, "the tightest turn possible" | revert cutback | |
| direction | turn; **up** paddles and gains speed | | |

`@T` also stands the rider up from the paddle, and does tube tricks and
floaters.

### Which buttons they are

`@A` and `@B` appear **only** in menu prompts — `@X,@A CONTINUE   @B BACK` —
beside the Xbox memory-unit strings the PC build carries over from the console
versions. The other four are the in-game ones, and the letters are the tell:
`S`, `C`, `T` and `X` read as **Square, Circle, Triangle and Cross**, the
PlayStation face buttons, which fits a PS2-led title.

That last step is a **reading**, not something the data states. Everything
above it is quoted.

The three hold-modifiers also rank themselves, which is the part that connects
to the recovered physics: a carve, then a grab turn ("aggressive"), then a tail
slide ("the tightest turn possible"). The engine's turn rate is a formula with
a gain in it (8b), and three buttons that progressively tighten a turn are
three values for that gain. The **order** is the game's; what the three
multipliers are is not recorded anywhere found so far.

## 8d. `TRICKDATA.DAT`, and what names a trick

### The trick table

95 lines in `SYSTEM.ST2`, read by one `sscanf` whose format string at
`0x679034` is `%[^,], %[^,], %[^,], %d, %d,` — three button tokens then two
integers, and all 95 rows have exactly those five fields.

**The tokens settle what 8c could only read.** They are spelled out:

```
PAD_SQUARE  PAD_CIRCLE  PAD_TRIANGLE  PAD_CROSS   PAD_L1  PAD_R1
PAD_U  PAD_D  PAD_L  PAD_R  PAD_UL  PAD_UR  PAD_DL  PAD_DR
PAD_NONE  PAD_LAUNCH  PAD_RELEASE
```

Square, Circle, Triangle, Cross, L1 and R1 is a **PlayStation pad**. So the
`@S`, `@C`, `@T` and `@X` of the tutorial text are those four face buttons —
inferred from the letters in 8c, confirmed here by a second file that has
nothing to do with the first.

`PAD_LAUNCH` and `PAD_RELEASE` are moments rather than buttons, which matches
the tutorial exactly: hold Cross up the face and *release it at the lip*.

The first integer is small — 0, 4, 7, 8, 20, 26 or 35 — and tracks the combo's
length: single-token rows are almost all 0, two-token rows 4 to 20,
three-token rows 26 or 35. It reads as a difficulty or a timing window and is
**not attributed**. The second is a score, 100 to 2400.

The table is positional and carries no names, and a sweep of `GLOBALTEXT.DAT`
finds no list of 95 trick names.

### What does name them: the clip table

The `.RPL` files' first manifest — 902 lines this document previously wrote
off as a build manifest of placeholders — is the **animation clip table, in
clip-id order**. 886 distinct names, in a clear scheme:

```
ALL_BAS_CROUCH          ALL_TRK_FACE_HEADSTAND_1   ALL_TRK_TUBE_SPITOUT_1
ALL_TRK_AERIAL_HOP_DOWN ALL_TRK_FLOAT_B_C_1        ALL_AIR_ROASTBEEF
ALL_TRN_GRAB_R_6        ALL_TRK_TUBE_LAYBACK_R_3   ALL_AIR_RODEO_1
```

`ALL_BAS_*` basics, `ALL_TRK_FACE_*` face tricks, `ALL_TRK_TUBE_*` tube
tricks, `ALL_AIR_*` and `ALL_TRK_AERIAL_*` airs, `ALL_TRN_*` turns,
`ALL_TRK_FLOAT_*` floaters, with `_L_n`/`_R_n` suffixes for left and right
variants at increasing intensity.

That the ids index it was a guess worth testing, and it held: **every** clip
id used by every shipped demo is in range and resolves to a real animation —
92, 75 and 92 distinct ids, none landing on a placeholder or past the end.
That is also an independent check on the per-frame record's clip field, since
a wrong mask would give ids that resolve to nonsense.

### A three-way agreement

Not every clip starts `ALL_`. The rest carry a **surfer's initials**:
`RM_BAS_STAND_1`, `NF_TRN_L_2`. And the demo that plays them is that surfer's
— `REPLAY0`'s header says surfer 6, which is row 6 of `SURFERDATA.DAT`, Rob
Machado, initials `RM`; `REPLAY8` says 5, Nathan Fletcher, `NF`.

So the replay header's surfer id, `SURFERDATA.DAT`'s initials column and the
clip table all agree, and the corpus test
`every_replay_clip_id_names_an_animation` asserts it: a demo's per-surfer
clips must carry its own surfer's initials.

The viewer's overlay now names the clip during demo playback, so what the
recorded surfer is doing can be read off the screen.

## 8f-2. What the recordings say about where a rider sits

A reconstructed wave can be checked against the game without reading any more
of the binary. Every `.RPL` sample carries both the rider's across-face
position and his height, and a surfer is on the water nearly all the time, so
binning one against the other **draws the cross-section of the water the game
put him on**. At Bells (`REPLAY8.RPL`, 1046 samples, median height per 4-unit
bin of z):

```
z      -45  -38  -33  -30  -28  -27  -26  -24  -22  -21
y      0.1 -0.5 -0.6 -0.4 -0.0  0.6  1.4  2.3  4.7  2.2
slope  0.00 -0.08 -0.01 0.09 0.28 0.41 0.54 0.58 1.59
```

Against this project's reconstruction of `BELLS.WAVE` at the same x: 0.0 at
z −56, −0.3 at −46, −0.8 at −32, 0.0 at −27, 1.3 at −25, 2.5 at −24, 4.5 at
−23 to −22. **The profile is substantially right** — the trough in front of
the wave is a real feature and not an artefact, and the crest height agrees
to within 0.2 of a unit. Three earlier attempts to decide which side of the
crest is the face each got it wrong; this settles it from the recordings.

One discrepancy is left, and the finer bins are what show it. The recordings'
face runs from z −28 to the crest at −22, six units of z for 4.7 of height,
with the slope climbing gradually: 0.28, 0.41, 0.54, 0.58. The
reconstruction's runs from −27 to −23, four units for 4.5, so **its face is
about half again as steep as the one the recorded riders are on**. That shows
up in a reimplementation as a rider who cannot follow the surface across it.

A caution on the coarse version of this table, which was wrong in a way worth
recording: at 4-unit bins the recorded rider appears never to cross z −24, and
that reads as the crest bounding him. At 1.5-unit bins he reaches −22 at 4.7
units of height and −21 at 2.2 — he **does** cross the crest, and the bins
were hiding it. A median over a wide bin is not a profile.

How hard a rider works the face, per demo:

| | Mundaka | Pipeline | Bells |
|---|---|---|---|
| height p50 | 0.10 | 2.13 | 1.10 |
| height p90 | 7.77 | 7.51 | 5.27 |
| height max | 10.94 | 11.58 | 11.13 |
| \|change in height\| /s p50 | 2.79 | 3.57 | 2.08 |
| crossing rate /s p50 | 2.77 | 2.08 | 3.86 |
| along-crest rate /s p50 | 5.30 | 4.85 | 6.12 |

So a rider is **low on the face most of the time and high in bursts**, crossing
at about thirty degrees to the crest and never parked. The height maxima are
around twice the wave's own height, which is air off the lip: `v²/2g` at the
recorded crossing rates accounts for it.

Reproduce all of the above with `cargo run --example ridestats`.

### A measurement that is only valid on a fixed clock

Every statistic of this kind is accumulated over tens of seconds of frames and
depends on how long a frame took. Two runs of one build of this project's
scripted-ride harness reported **71.3%** and **95.9%** of a ride off the face
before its clock was fixed; calibrating against that fits the frame rate rather
than the game. The rider's step and the wave's phase accumulator both have to
come off the same fixed step, not just the rider's.

## 8f-3. `FUN_004b50e0`: how the rider is put on the wave

Read in full, this corrects two earlier conclusions in this document.

### `y = f(x, z)` is the out-of-bounds fallback, not the model

`FUN_005c25d0` has two paths and a bounding-box test chooses between them:

```c
if ((*param_1 < DAT_006840b8) && (DAT_006840b4 < *param_1) &&
    (param_1[2] < DAT_006840c0) && (DAT_006840bc < param_1[2])) {
    // ... pack flags from param_1[3..6], then:
    return FUN_005c0cd0(&local_2c);
}
// otherwise:
param_1[1] = (float)FUN_005b71b0(*param_1, param_1[2]);   // y = f(x, z)
```

So the plain `y = f(x, z)` line is what runs when x and z are **outside** the
box at `DAT_006840b4..c0` — the wave's active area. Inside it, which is where
a ride happens, the work is `FUN_005c0cd0`. An earlier section of this
document read the fallback as the model; it is the fallback.

The block handed in is nine fields, not three:

| field | from (`FUN_004b50e0`) | meaning |
|---|---|---|
| `[0] [1] [2]` | zeroed | x, y, z — `[1]` is written on the fallback path |
| `[3]` | `in_ECX + 0x9f4` | the axis the constraint later dots against |
| `[4]` | `in_ECX + 0x9e8` | |
| `[5]` | `in_ECX + 0xa48` | set to 5 later in the same function |
| `[6]` | `in_ECX + 0x338` | the 540-byte wave block |
| `[7] [8]` | `DAT_00684554/8`, or `dist + 1.0` | two radii; see below |

`FUN_005c25d0` tests `[3]`, `[4]`, `[5]` and `[6]` against zero as floats and
turns each into a flag bit (`2`, `0x20`, `0x40`, `8`, with `0xc` when
`param_2`), so they are optional inputs and outputs rather than a fixed
signature. `FUN_005c0cd0` is the next thing to read.

`[7]` and `[8]` are `DAT_00684554` and `DAT_00684558` when the rider was not
on the wave last frame (`+0x98d == 0` sets them to 1.0 and 0.0 instead), and
otherwise both are `|body position - last solved point| + 1.0` — a search
radius that grows with how far he moved.

### The query point is the rider's own position

```c
local_2e4 = 0.0;  local_2e0 = 0.0;  local_2dc = 0.0;
uVar9 = FUN_005c25d0(&local_2e4, CONCAT31((int3)((uint)local_2cc >> 8), uVar9),
                     cVar4 == ' ', uVar12, 0, 0xffffffff, 0xffffffff);
// ... local_2cc = in_ECX + 0x338
```

`FUN_00406ba0` settles this, and it is three lines:

```c
void FUN_00406ba0(undefined4 *param_1) {
  undefined4 *in_ECX;
  *in_ECX = *param_1;  in_ECX[1] = param_1[1];  in_ECX[2] = param_1[2];
}
```

A three-float copy into its `this`. Ghidra does not resolve the `ECX` that
selects the destination, which is why the block appears to be zeroed and never
filled: the zero stores are followed immediately by
`FUN_00406ba0((float *)(iVar5 + 0x20))`, with `iVar5` the body, and the copy
overwrites them. **The query point is the rider's own world position.**

That is an inference about which local `ECX` holds, not a decoded register.
What supports it: the copy sits between the zero stores and the call, the
destination is three floats wide, and the body's position otherwise never
reaches the solver at all. What would refute it: any other three-float local
live across those lines.

So the rider's position is the query, the box test decides whether the full
solver or the height-field fallback answers it, and the answer is assigned
back to the body. "He moves in the world and the wave says where he is" is
right; which of the two answers he gets depends on a box that has not been
read.

The 540-byte block at `+0x338` is copied to `+0x11c` every frame as the
previous frame's version, and the other `FUN_005c22b0` branch writes into a
540-byte local, so it is a double-buffered wave state of exactly that size.

`FUN_005c22b0` then replaces the solved point with the marker-1 line's for x
inside a range table at `DAT_0090cd38`, as recorded in 8f.

### The constraint is perpendicular to the direction of travel

```c
offset = *(in_ECX + 0xa88..0xa90) - solved_point;
fVar2  = dot(offset, direction);          // direction = local_308/304/300
perp   = offset - direction * fVar2;
FUN_00403440(perp * (DAT_0066834c + DAT_0066834c));
FUN_00403440(along * param_1);            // param_1 is dt
FUN_00403440(along * 30.0);
```

The offset between the body and the solved wave point is decomposed about the
direction of travel, and only the **perpendicular** remainder is scaled by
`2 * DAT_0066834c` and pushed. The along-travel component is pushed separately,
once scaled by `dt` and once by `30.0`.

So the wave holds a rider onto itself across his direction of travel and
treats motion along it differently — which is what a board with fins does,
but as a constraint rather than as friction. A reimplementation that springs
the rider isotropically towards the surface is not modelling this.

Near the end the body's position is **assigned** outright:

```c
*(iVar5 + 0x20) = local_2fc;   // x
*(iVar5 + 0x24) = local_2f8;   // y
*(iVar5 + 0x28) = local_2f4;   // z
```

which confirms the placement model in 8b: nothing integrates the rider's
position.

### The momentum's direction is read from the other object

```c
fVar2 = *(in_ECX + 0xa84) - _DAT_006682c0 * _DAT_006682c4 * param_1;
*(in_ECX + 0xa84) = fVar2;
if (7.0 < fVar2) *(in_ECX + 0xa84) = 7.0;
pfVar15[0x1b] = local_308 * fVar2 * mass;
pfVar15[0x1c] = local_304 * fVar2 * mass;
pfVar15[0x1d] = local_300 * fVar2 * mass;
```

The scalar is the decayed, 7.0-capped value at `+0xa84`
([`SPEED_SCALAR_CAP`]), as already recorded. The direction it multiplies is
`local_308/304/300`, which Ghidra shows **uninitialised at this point**: they
are filled by `FUN_00406ba0(iVar5 + 0x1934)` on the line above, through a
vector-stack machine (`FUN_00403440` pushes, `FUN_00406490` and
`FUN_00406b60` pop) that the decompiler cannot follow. `iVar5` here is
`*(in_ECX + 0x9c0)` — the same companion object whose `[0x34]` gates the
thrust.

`FUN_00406ba0` is a three-float copy into its `this` (see above), so
**`local_308/304/300` are the vector at `+0x1934` of the `+0x9c0` object** —
there is no vector-stack machine hiding it, only an unresolved `ECX`.

So the momentum's direction is a stored vector on the companion object, and
the open question is now specific: **what writes `+0x1934`, and is it a unit
vector?** If its magnitude runs to about four, the 7.0-capped scalar gives the
30 the recordings reach. That is the single number that would close the
top-speed gap, and it is one cross-reference away rather than behind a machine
the decompiler cannot follow.

## 8f-4. The rider update, and the force build-up

The function this document called the per-frame rider update, `FUN_004b50e0`,
is not it. It has **no direct callers**: its only reference is a call at
0x4b2641 inside a large function at **0x4b2480**, ending near 0x4b4d1e, that
Ghidra never defines — so `procedure_pseudo_code` fails on it and it has to be
read as disassembly. That function is the real update, and it dispatches on
board mode `[esi+0x9a8]`:

| mode | path |
|---|---|
| 2 | `FUN_004b50e0` — a guided/rail mode |
| 8 | `FUN_004b58f0` |
| 6 | the normal inline physics, below |
| other | logs *"Board under animation control. Untested."* |

Everything 8f-3 records about `FUN_004b50e0` — the closest-point solve, the
marker-line rail, the arena box, the momentum direction at `+0x1934` — is
therefore **mode 2 only**, not riding. And `+0x1934` is exactly `±(1, 0, 0)`:
`DAT_006e6814/18/1c` are set by the initialiser at 0x4a9e10 to 1.0, 0.0, 0.0,
so that mode's momentum runs along world x at a speed capped at 7.0.

### Objects and the frame order

`esi` in the update is a controller object. The surfer object is
`*(Ctl + 0x9c0)` and holds the controller back at `surfer + 0x36c`; the physics
body is `surfer + 0x374`. Body `+0x00` is mass and `+0x04` inverse mass, both
set to **1.0** by the constructor at 0x4efcf0 and the reset at 0x4adb50, so
momentum and velocity are the same number and a force is an acceleration.
Body `+0x20/24/28` is position, `+0x6c/70/74` momentum, `+0x2c..0x68` the
orientation matrix.

`FUN_004cc3d0` sets the order: the surfer state machine `FUN_004d6f30(dt)`
first, which zeroes `Ctl+0x18` at 0x4d7339; then the body step
`FUN_004eff90(dt)`, an RK4 whose derivative is `d(pos)/dt = p/mass` with the
body force array at `+0x08..0x10` (never written, so momentum is unchanged
there); then `FUN_004d78b0(dt)`, which calls the update through a vtable slot.

### The forces

```text
vrel = v - (0.5*W.x, W.y, W.z)          // W = water velocity, Ctl+0x9e8
h    = R_body * localdir(Ctl+0xf8)       // and +0xf8 is (0, 0, 1)
F += |n.y * -g| * n                      // normal support, only if Y.n > 0
F += (0, -g, 0)                          // gravity
F += -4.0 * m74 * (vrel - (vrel.h)h)     // the fin, lateral only
F += -0.1 * m60 * vrel                   // linear drag, on all of it
F += k * (Ctl+0x18) * h                  // thrust
F *= stat                                // 0.85 .. 1.0
p += F * dt
```

- The **support force** cancels gravity's component along the surface normal,
  so what is left of gravity is its in-plane part. A rider accelerates down a
  face without being dragged through it, and no separate slope term is needed.
- The **fin** is `-4.0` (`DAT_006682a8`) times the part of a rider's velocity
  *relative to the water* that is not along his board. This is what carries him
  across a wave when he turns.
- The **linear drag** is `-0.1` (`DAT_006682a4`) times the whole of `vrel`.
  Because it acts relative to the water it also pulls a rider towards the
  water's own velocity, which is the carry.
- `m74` and `m60` are 1.0 while riding and **0.22** in zones 9 and 0xa and when
  `Ctl+0xa68` is 4 or 5. `m60` also ramps with position: where
  `d = (pos - P1b).a > 0`, `m60 = 1 + 15 * d / ((P1d - P1b).a)` with `P1b` and
  `P1d` from `FUN_005c2470(0x1b)` and `(0x1d)`, `a = Ctl+0xa94`, and 15 at
  `DAT_006682b4` — up to sixteen times the drag. Both are clamped so a frame
  cannot over-correct: `m74 <= 0.95/(4.0*dt)`, `m60 <= 0.95/(0.1*dt)`.
- **Thrust is zero while riding.** `Ctl+0x18` is zeroed at the top of every
  surfer pass and written only by the state-7 handlers (`FUN_004b5fd0`, with
  `Ctl+0x04` = 17.0 and factors 0.18 and ±0.09). `k` is 1.0, or 4.5/3.0
  (`DAT_00668318/1c`) in zones 9/0xa.
- `stat` is `surfer+0x19f8`, written at 0x4cb9e7 as
  `0.85 + (1 - 0.85) * (A + B) / 30` from runtime attributes, so every force is
  scaled by about 0.85 to 1.0. The airborne path skips it.
- Gravity is per beach: `1.0` (`DAT_00668298`) times a table entry at
  `0x6e9928` with stride 0x214, indexed by `*(DAT_0071bff4 + 0x268)` — which is
  the **beach index**, not a mode. In the air it is `20.0 * 0.72 = 14.4`.

### The constraint and the air

Position is snapped, not sprung: the query point is `pos + R*(0,0,0.2)` (the
board offset `DAT_006e2b28`), and when the surface gap is under
**0.05** (`DAT_0062e5ac`) the position becomes `surface - R*(0,0,0.2)` on all
three axes. The gap is compared at 0x4b2dde and the airborne flag `+0xe8` is
set at 0x4b3005 when it is larger, so **leaving the water is one subtraction**
rather than an event. The result is then clamped to the arena box from
`FUN_005c2760` with 5.0 margins.

Landing applies `p.y *= 0.25` (`DAT_0062e40c`) out of the air states 0xc, 0xb,
0x59 and 1 when no trick predicate fires. An earlier version of this document
recorded that no landing penalty had been found; it is on the **vertical**,
which is why.

The deliberate launch is a state transition rather than a force. The surfer
enters state 0x57 when the zone `Ctl+0xa48` is in {7, 0x10, 8, 2, 0xf}
(0x4cdcd2), or {7, 0} after an animation ends (0x4d56b8); the 0x57 case at
0x4d0b8b moves to **state 0x12** with `+0x34 = 6` when `(-Z).n > 0.65`
(`DAT_00633020`) or the zone is 2, 0xf or 0x10, and then calls
`FUN_004af8d0(1.0)`, which applies:

```text
p.x -= 0.28 * W.x;  p.z = 0
p.y += 20, or 25 if Y.n > 0.93 and FUN_004b2250()
p.y *= stat[0] * 0.59
p.x *= 0.85
// horizontal part re-projected perpendicular to Ctl+0xaa0, magnitude kept
// in the 25 case, p.z = -4.5
```

`FUN_004b0520(type, flag)` is **not** a launch: it sets `+0xa34 = type` and
`+0xa08 = 1`, which is the bail path, and plays the wipeout animation through
`FUN_004d8db0`. `FUN_004b2250` is a boolean lip/curl test against
cross-section control points, not a momentum integrator as this document once
had it.

### What of this a reimplementation needs

In dependency order: mass 1.0; in-plane gravity via the support force; the fin
at 4.0 on velocity relative to the water; the linear drag at 0.1 on the same
quantity, which supplies both dissipation and the carry; no thrust while
riding; the landing cut on the vertical; and the 0.05 surface gap for the air.
The zone codes in `Ctl+0xa48` gate most of the multipliers and are not yet
enumerated.

## 8g. Where a rider's speed comes from

Everything recovered about the rider says he should not be able to surf. There
is no gravity constant, no drag, no clamp on `|v|`, and the thrust runs in one
state — so a rider who has stood up should hold whatever speed he stood up
with, for ever. All of those are true and none of them is the whole story.

The recordings supply what is missing. Over **2,634 steps** the change in
specific kinetic energy correlates **−0.46** with the change in height:

```
d(v²/2) = -g dh,    g = 23.6 units per second squared
```

negative on each of the three demos separately (−0.42, −0.57, −0.34), with
climbing costing speed on every one (−0.4 to −1.0 a step) and dropping gaining
it (+0.3 to +0.8). The per-demo slopes are 18.1, 30.5 and 21.8.

That is measured, not read. **What the engine does to produce it is open**: the
rider's position is *assigned* to the solved wave point rather than integrated,
so the exchange may fall out of being placed on a moving surface rather than
being a term anyone wrote. `examples/energy` is the measurement.

### The drop has to be the rider's own

Measuring it as his absolute height change is wrong, and wrong in a way that
looks right until you check: it charges him for the wave rising under him,
which is work the wave does. Done that way he has no energy source at all and
his median speed falls to 4 against the recordings' 8.7 to 10.4. The drop must
be taken over the surface **as it is now**, between where he was and where he
is — the height he climbed by his own doing.

### Leaving the water needs no threshold

A rider follows the surface only while the surface can hold him, and it stops
being able to the moment staying on it would need a downward acceleration
greater than `g`. Past the lip the water falls away faster than that and he is
airborne by arithmetic. Landing is the same test from the other side.

Two things have to be right for it to behave. The vertical is a *component of
his velocity*, so it is clamped to his speed — without that the warped surface,
rebuilt every frame from a travelling break, launches him off its own arrival
and he reaches a height of 579. And in the air the height-for-speed trade does
not apply, because the height he gains there was bought at launch.

With those, a scripted ride is **airborne 33% of the time against the
recordings' 32%**, with speed p50 9.1 against 8.7–10.4 and p10 3.7 against
1.9–4.1.

### Measuring the feel instead of arguing about it

`KSPS_RIDESTATS=<seconds>` flies a scripted ride and prints the same statistics
`examples/ridestats` measures from the demos. Three bugs came out of it that
no amount of looking would have found:

- the crest **wrapped**, teleporting the board the length of the wave — a
  696-units-a-second spike against a recorded maximum of 52;
- crossing the face was **scaled** by the row spacing at the starting row and
  applied to offsets of fourteen units, so the board crossed at sixty units a
  second while travelling at fourteen. It walks the face a fraction of a row at
  a time now, the way `ride_row` inverts the profile in x;
- the pilot has to **track the breaking part of the wave**, because the wave is
  flat everywhere else. That is a finding about what the game expects a player
  to be doing, not just about the harness.

## 8f. The beach's lighting block: `BEACHDATA` columns 46–66

`FUN_005c4b10` copies columns 46 to 66 out of the level's 532-byte record into
a block of globals at `0x684564`, and `FUN_005c5050` installs them. Reading the
consumer is what names them, and it names two outright.

### Columns 47 and 48 are light colours

Both are passed on with every RGB component **doubled** and the alpha passed
through untouched:

```
FUN_004a82b0(col48.r*2, col48.g*2, col48.b*2, col48.a,
             col47.r*2, col47.g*2, col47.b*2, col47.a)
```

The stored default in `.data` is `0.5`, which doubles to exactly `1.0` — a
neutral light. **A surface colour would be stored at the value it is drawn
with**; the doubling is what says these are lights. Reading the values back
agrees: Bells gives a dim olive `(0.30, 0.40, 0.22)` and a brighter blue
`(0.52, 0.80, 1.06)`, which is a ground colour and a sky colour.

### Columns 64 to 66 are the light direction

The engine normalises them and hands the result to a direction setter — and the
shipped values are **not** unit length, 1.044 on most beaches and 1.459 at
Pipeline, which is precisely why it has to. A table of directions the code must
normalise is a table of directions; one already normalised would prove nothing.

### Three checks the table had no hand in

- **Night is darker.** Both colour pairs drop sharply on the night versions of
  a break, and Teahupoo — which ships day, evening and night — comes out
  ordered.
- **Night is also lower.** Bells at night drops the direction's middle term
  from `0.3` to `0.1`, putting the sun nearer the horizon, while 23 of the 25
  beaches share one default direction.
- **Currens Point, a sunset level, carries an orange** in the second pair.

### What is recorded but not claimed

Columns 49..52, 53..56 and 57..60 go to three further setters, and the last
component of the third group is scaled by a distance fade,
`(far - current) / (far - near)` clamped to `[0, 1]`. All three have the shape
`(a, b, 0, c)`: columns 51, 55 and 59 are zero on every beach and 52 and 56 are
constant. A pair of small signed numbers, a zero and a per-group strength,
three times over, reads as **three layers with scroll rates** — the same guess
the earlier survey made from the shape alone. It stays a guess: the setters
write BSS that nothing reads by absolute address, so they are reached through a
pointer not yet followed. The shape is asserted by
`the_lighting_groups_share_one_shape`; the meaning is not.

### A correction

The first pass at this read `FUN_005c5050` as the **water** colour and nearly
wired columns 47/48 straight onto the wave's material. The consumer turned out
to be lighting and fog — the distance fade and the normalised direction at the
end are what gave it away — and the doubling says light rather than surface.
Had the viewer used them as water, the night beaches would still have looked
plausibly darker, which is exactly the kind of agreement that makes a wrong
reading stick.

## 8e. `SURFERDATA.DAT` — the roster, and who a recording cast

Fourteen lines in `SYSTEM.ST2`, read by one `sscanf` whose format string sits
immediately before the `surferdata.dat` literal in `.rdata`:

```
%[^,] x7, %d x8, %[^,] x2, %d x3, %[^,], %d
```

22 conversions, and every shipped row has exactly 22 fields — the same test
`BEACHDATA` and `WAVEDATA` are held to.

### A surfer's id is their line number

This is the part worth having, because it is what lets a recording be shown
with the right model. Two facts in different parts of a `.RPL` agree on it:

- the header records the surfer as a bare index;
- the clips the rider plays are prefixed with that surfer's **initials**,
  which is column 6.

`REPLAY8.RPL` records surfer 5 and plays `NF_TRN_R_5`; line 5 is Nathan
Fletcher, initials `NF`. Nothing inside the file ties those two together, so
their agreeing fixes the indexing. The corpus test
`a_replay_s_surfer_id_indexes_the_roster` asserts it across all three demos.

It has to be tested against the clips the **frames actually select**, not the
file's clip table: that table turned out to be a global manifest listing other
surfers' clips too, which is what the first version of the test caught when
REPLAY0 — Rob Machado — was found naming a `KS_` clip it never plays.

### What the columns are

| column | what |
| --- | --- |
| 0 | the id, and the stem the mesh and entity are named after |
| 1 | the personality object |
| 2 | the `.ST2` stem under `SURFERS` |
| 3, 4 | given and family names |
| 5 | the display name |
| 6 | the initials, which prefix this surfer's clips |
| 15, 16 | board names |
| 20 | the possessive the front end uses |

`KellySlater` gives `KELLYSLATER.XBMESH` and `KELLYSLATER.ENT` inside
`KELLYSLA.ST2`, and his clips live in `SURFERS/AUXSTASH/KELLYSLA/KS_AUX.ST2`.
The eight numbers at 7..15 are plainly ratings and flags — 9 looks like a
height in centimetres — but nothing in the binary has been followed to confirm
which is which, so they are left as read.

### The board wears its rider's graphics

`BOARD.XBMESH` in `SYSTEM.ST2` names its textures by bare stems — `brdtop`,
`brdbot`, `fnbld`, `fnbl`, `fnwhd` — and **nothing in the data is called any of
those**. Each surfer's stash holds them prefixed with his initials:
`KS_BRDTOP`, `NF_BRDBOT`. That confirms the runtime prefixing this project had
already guessed at from the other end, when a handful of board and fin textures
would not resolve; the board asking for exactly the unprefixed stems is what
settled it. All five resolve once the prefix is tried first.

## 8c. Two methods, and one of them nearly went wrong

### Most "who writes this field?" questions do not need a decompiler

A global's address is four literal bytes in the instruction stream, and a
field's offset is four more. So finding every reference to one is a search over
`.text`, not a decompilation: `DAT_00952a20`'s single writer came back in about
a second, against the two minutes a decompiler run costs on this binary. The
same scan found `+0xa84`'s six writers and showed that `0x6e9768` has **thirty
references and no writes at all**, which is itself the answer — it is BSS,
filled by a block copy rather than by any instruction.

### But the obvious way to do it is wrong

The first version decoded *backwards* from the four matched bytes until it
found an instruction containing them. That produces confident nonsense:
`adc eax, 0x6e9768`, `or eax, 0x948cc0`, `sbb eax, 0x951bc0` — none of which
exist. The same four bytes sit inside other instructions at other alignments,
and a wrong alignment usually still decodes into something.

The fix is to sweep forward from real function entries, which MSVC marks by
padding runs of `0xCC`, so every instruction reported begins where an
instruction actually begins. Under that sweep `0x6e9768`'s "writes" vanish and
`DAT_00952a20`'s single writer survives unchanged — which is the check that
matters, because the mirror-flag finding was made with the broken version.

That is the third time in this effort that something decoded cleanly and was
still wrong, after the jump table read at the wrong stride and the two
readings taken from the shape of the data alone. **A decode that does not
complain is not a decode that is correct**, and the way to tell the difference
is always the same: start from a boundary you have independent reason to
trust.

## 9. Evidence

| What | Where | Evidence ID |
|---|---|---|
| `.snmx` strings | `search_strings "snmx"` | `ev_0a6069e9d947154752131d4ad0008b92002623e76de654383a0f2714ac54ee28` |
| `"NEWENT"` string | `search_strings "NEWENT"` | `ev_eeb844091772c2ae2593d53585c59054070794bc74b1fd1cd78e732c7ec232c8` |
| its only xref | `xrefs 0x67e574` | `ev_81cd52eee9ccb88445ea476a7926982eab659c96b483a7acb98e37c999325cc9` |
| entity loader identity | `resolve_containing_procedure 0x57185f` | `ev_73e88be2b962bd85988d726d00f911d217e47a612ee2ed746048df5dac3f7be7` |

The census, the 15x15 wave grids, the 98.5% meshfile resolution and the
369/432 balance figure are measurements over the shipped data, reproducible
with `tools/ngltext.py`.
