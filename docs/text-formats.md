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

## 4. `.WAVE` — the wave control grid

```
adf654ad, 2
15, 15
-38.000381, 0.000000, -13.549957, 4, 0, 128, 128, 128, 128
...
```

A hex id and a flag, then grid dimensions, then one row per grid point: an
`xyz` position and six integers (the last four look like a colour, given the
`128, 128, 128, 128`).

Verified across all 27 files: **every one is a 15x15 grid and the row count
equals `width * height` exactly**, 225 rows apiece, 9 fields each, 6,075 rows
in total. So the wave is a fixed-resolution deformable sheet, not a mesh.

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
- `.IFL` — one line naming a `.tga`. An indirection for animated textures.
- `.CAM` — bare number columns: a time or distance axis and tuning values.
- `.FON` — font metrics, `;;`-commented.

## 7. What is *not* solved

Being explicit, because the grammar looks easier than it is.

`chunkend` **terminates a keyword's list; it does not close a generic bracket.**
Which keywords open a chunk is context-dependent, so the token stream is not
bracket-balanced on its own. A candidate opener set of
`{node, entity, sky, conglom, collide, capsule, bone, lensflare, PARTICLE,
visrep}` balances only **369 of 432** `.ENT` files, and the failures show why:

- `BUBBLES.ENT` starts with `PARTICLE`, not `"NEWENT"` — a **second top-level
  grammar** with its own keywords (`billboard`, `material`, `radius`, `life`,
  `rate`, `growfor`, `fadefor`, `motion`, `LOCAL_SPACE`).
- In `LENSFLARE.ENT`, `lensflare` introduces a property group with no
  `chunkend` of its own, while the `flare` entries inside it each have one.

So a complete `.ENT` parser needs the engine's schema. The entity loader is
**`FUN_00571140`** (found via the `"NEWENT"` string at `0x67e574`), and at
6,692 bytes it is a substantial read — the right next target for this format,
not something to infer from the data.

`tools/ngltext.py read_ent` therefore extracts only what is unambiguous —
entity kind, node names, `po` transforms, `meshfile` references, collision
primitives — and **counts every keyword it does not model** rather than
dropping it silently, so the gap stays visible.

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
