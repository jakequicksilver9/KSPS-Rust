# Phase 1 — Recon

**Date:** 2026-10-13
**Target:** `C:\Projs\KSPS\Kelly Slater's Pro Surfer\` (PC/Windows, Aspyr 2003, ported by Beenox). Install confirmed running by Jake.
**Source media:** `DISC 1`, `DISC 2` extracted alongside.

Per `ReadMe.txt` (June 4, 2003): Windows 98/ME/2000/XP, **DirectX 8.1+**, GeForce 2-class T&L hardware, 550 MB install.

---

## 1. Executables — use `kspsOLD.exe`

`Game\` contains two executables of **identical size** (2,805,760 bytes):

| File | PE link timestamp | SHA-256 (first 24) |
|---|---|---|
| `kspsOLD.exe` | **2003-08-18 08:52** | `0E454E4597FF52C50B45FD66` |
| `ksps.exe` | **2012-09-09 23:15** | `A27039784045D38985F2CDAB` |

Both are **PE32, x86-32** (machine `0x14c`, magic `0x10b`, 5 sections) — exactly what the plan assumed, and what REA's Ghidra provider accepts.

They differ in only **464 bytes** at identical size, with the earliest differences in the PE header region. That is the signature of a small post-hoc binary patch, not a recompile — most likely a compatibility patch applied long after release (a 2012 link date on a 2003 title is not an Aspyr build).

> **Decision: reverse `kspsOLD.exe`.** It is the authentic 2003 Beenox/Aspyr build. `ksps.exe` is the one that launches, so it stays the runtime target for dynamic work, but all static analysis and any claim about original behavior should cite `kspsOLD.exe`. Worth diffing those 464 bytes early to confirm the patch is inert with respect to game logic.

`binkw32.dll` (377 KB) ships alongside — **Bink video confirmed**, as the plan anticipated.

---

## 2. Asset census — the scope is far smaller than assumed

Recursive count under `Game\Data\`:

| Ext | Count | Status |
|---|---|---|
| `.wav` | 425 | **Standard.** No RE needed. |
| `.st2` | 209 | **The one real unknown.** Primary Phase 2 target. |
| `.bik` | 47 | **Bink.** Known format, existing decoders. |
| `.xsh` | 17 | Unknown — likely shaders. Low priority. |
| `.dds` | 9 | **Standard DirectDraw Surface.** No RE needed. |
| `.rpl` | 3 | Replays — see §5, potentially valuable. |

**This collapses Phase 2 dramatically.** The plan budgeted for reversing archives, textures, models, audio *and* animation formats. In reality audio is plain WAV, UI textures are plain DDS, and video is Bink. Essentially **one container format — `.ST2` — gates everything.**

### Data layout

```
Game/Data/
  COMMON.ST2  FRONTEND.ST2  LEGAL.ST2  SYSTEM.ST2   # top-level bundles
  BEACHES/     25 .ST2   # ANTARCTI, BELLS, JAWS, GLAND, KIRRA, CORTESBA, …
  CHALLENG/    23 .ST2   # per-level challenge definitions
  SURFERS/     26 .ST2   # KELLYSLA, BRUCEIRO, KALANIRO, LISAANDE, …
  interface/    9 .dds
  SOUNDS/      english/ , Streams/
  DEMOS/        3 .rpl
```

One `.ST2` per beach and per surfer — so a single working ST2 reader unlocks levels, characters and challenges at once.

---

## 3. ST2 container header — decoded and verified

A 64-byte header, **validated against all 209 ST2 files** (not a sample):

| Offset | Value | Meaning |
|---|---|---|
| `0x00` | varies | Payload size. Always `size_on_disk − 0x00` > 0 (12 KB–44 KB of trailing data). |
| `0x04` | **`0x00045AFE`** | **Format magic / version.** Byte-identical in all 209 files. |
| `0x08` | 31–685 | **Entry count.** Scales with file size (193–337 for beaches; 685 for `SYSTEM.ST2`, 31 for `LEGAL.ST2`). |
| `0x0C` | **64** | Header size. Constant in all 209. |
| `0x10` | **64** | Constant in all 209. |
| `0x14` | varies | Offset — near end of file; start of the directory/TOC region. |
| `0x18` | = `0x00` | Mirrors the payload size. True in all 209. |
| `0x20` | = `0x14` + 64 | Derived offset. True in all 209. |
| `0x24` | varies | Size of the region at `0x14`. |
| `0x28`–`0x37` | zero | Reserved. |
| `0x38` | **`0xDEADF00D`** | Guard. Present in **209/209**. |
| `0x3C` | **`0xDEADF00D`** | Guard. Present in **209/209**. |

Invariants confirmed across the full corpus:

- `guard@0x38 == guard@0x3C == 0xDEADF00D` — 209/209
- `field@0x04 == 0x45AFE` — 209/209
- `field@0x0C == 64` — 209/209
- `field@0x18 == field@0x00` — 209/209
- `field@0x20 == field@0x14 + 64` — 209/209

The `0xDEADF00D` sentinel and the self-consistent size fields indicate a debug-friendly, well-structured container. Next step is the entry table at `0x14` — with a known entry count, the per-entry stride is directly measurable (`field@0x24 / count`).

---

## 4. Symbols leaked by the binary

The build shipped with source paths and symbol strings intact — the outcome the plan hoped for.

### Source tree (from `__FILE__` strings)

```
C:\Projets\ksps\Src\ks\SaveLoadFrontEnd.cpp
C:\Projets\ksps\Src\hwospc\pc_file.cpp
C:\Projets\ksps\Src\hwospc\pc_rasterize.cpp
C:\Projets\ksps\NSL\PC\nsl_pc_ext.cpp
```

"Projets" (French) matches Beenox, a Québec studio. The layout corroborates the publicly documented architecture and adds the port layer:

- `Src\ks\` — game code (KS = Kelly Slater)
- `NSL\PC\` — audio/streaming layer, PC backend
- `Src\hwospc\` — **Beenox's PC hardware/OS abstraction**, where the console original's platform layer was replaced

### C++ symbols (from format/log strings)

```
hw_rasta::begin_scene          hw_rasta::end_scene
hw_rasta::send_context         hw_rasta::send_indexed_vertex_list
hw_rasta::send_texture
light_manager::frame_advance   light_manager::prepare_for_rendering
world_dynamics_system::play_scene_anim
entity::movement_info
os_file::read
stash::is_stash_open           stash::get_stash_name
```

Two things worth noting:

- **`hw_rasta::*` is the rendering entry surface.** `send_indexed_vertex_list` / `send_texture` / `begin_scene` / `end_scene` is a complete draw-submission API. Naming these four functions in Ghidra gives an immediate foothold in the renderer.
- **`stash::*` is the asset-container concept** — almost certainly the ST2 reader. One observed string references `STASH_SURFER` and a `stash_filename`, which maps directly onto `SURFERS\*.ST2`. **`stash::is_stash_open` is the single best entry point for reversing the ST2 format**, and `os_file::read` sits underneath it.

---

## 5. `DEMOS\*.RPL` — possible free trace data

Three replay files ship with the game. If they are recorded **input** streams rather than baked transforms, they are pre-made deterministic input sequences straight from the developers — exactly the input side of the Phase 3 differential harness, with no capture work required. Worth inspecting early; cheap to check, high payoff.

---

## 6. What this changes in the plan

1. **Phase 2 shrinks to one format.** ST2 only; WAV/DDS/BIK are off the critical path.
2. **The ST2 header is already decoded and corpus-verified.** Phase 2 starts from the entry table, not from zero.
3. **`stash::` and `hw_rasta::` give named entry points**, so the first REA/Ghidra sessions are targeted rather than exploratory.
4. **Use `kspsOLD.exe` for static analysis**, `ksps.exe` for runtime.
5. **Bink is confirmed** — the plan's "stub the cutscenes" call stands.

---

## 7. Open items

**Resolved 2026-10-13 (see `st2-format.md`):**

- ~~Entry-table layout at `0x14` — stride and field meanings.~~ **Done.** The
  header is fully decoded from the loader's own debug strings; entry stride is
  64 bytes and payload addressing is proven against 5,407/5,407 DDS entries.
  `tools/st2.py` extracts any stash; `verify` reports 209/209 conformant.
- ~~What the 12-44 KB of trailing data past `field@0x00` holds.~~ **It is the
  index itself** — the TOC is the last region in the file, not the first.
- ~~Diff the 464 bytes between the two exes.~~ Counted and located (starting in
  the PE header region); still worth confirming the patch is inert, but static
  analysis now runs against `kspsOLD.exe` regardless.

**Note on §3 of this document:** the header table there was written before the
loader was decompiled and mislabels several fields (`field@0x00` is
`index_offset`, not payload size; `0x14` is `stored_size`, not the TOC offset).
`st2-format.md` supersedes it. The invariants listed in §3 all still hold — they
were correct observations with the wrong names attached.

**Still open:**

- ~~**The key hash function**~~ **Solved, and it was not a hash.** The key is the
  asset path, packed 6 bits per character against an alphabet that is a literal
  in the binary. All 12,761 keys decode to clean names with zero failures, so
  every asset's real path is recovered. `tools/st2.py find` does name lookup.
- ~~**What consumes the `temp` region**~~ **Solved.** It holds the payloads of
  all `type == 1` (script/text/entity) entries. `byte@0x29 & 2` on each index
  entry selects stored vs. temp; reading everything from `stored` silently
  returns garbage for those assets.
- ~~`.XBMESH` — the next format on the critical path.~~ **Solved, see
  `xbmesh-format.md`.** It is the Xbox variant of the NGL engine's mesh format,
  loaded by `nglLoadMeshFile` as a memory image with in-place pointer fixups.
  `tools/xbmesh.py` reads, validates and exports it; `verify` reports 486/486
  shipped files conformant with all 216,339 vertices checked. One file
  (`GALAXY.XBMESH`) is an older version the shipped engine itself rejects.
- ~~`.ANMX` — skeletal animation.~~ **Solved, see `anmx-format.md`.** Each file
  carries both the skeleton (a first-child/next-sibling tree of 6-bit packed
  node names — the *same* encoding as the ST2 key) and the animation (position,
  rotation and scale key streams). `tools/anmx.py verify` reports 2,359/2,359
  conformant, 108,254 nodes and 384,746 keys checked.
- ~~Level, terrain and wave data.~~ **Surveyed; almost all of it is text.** See
  `text-formats.md`. 1,407 of 12,761 ST2 entries are text, including the whole
  level graph (`.SCN`, `.TER` with its BSP tree, `.BEACH`, `.BREAK`, `.WAVE`),
  the sound banks (`.ENX`), the challenge system (`.ICON`) and entities
  (`.ENT`). `.BEACH` and `.BREAK` document their own format in comments.
- **Still genuinely unknown: only `.PANEL` (39), `.ANIM` (26), `.SNMX` (2) and
  `.MAP` (1)** — 68 entries. None blocks getting a level on screen.
- ~~The full `.ENT` chunk schema.~~ **Solved from the entity loader**
  (`FUN_00571140`). The opener set and inline arities come from the loader's own
  dispatch chain, not from guessing at the token stream; `tools/ngltext.py
  entcheck` parses 140/141 distinct files with a balanced chunk stack, and the
  141st (`LENSFLARE.ENT`) is one `chunkend` short in the shipped asset itself.
- **`.ENT` is the glue between the two binary formats.** Each node carries
  `animid` (an `.ANMX` node name) and `bone` (an `.XBMESH` bone index), so the
  mesh/animation binding is declared rather than inferred. 99.7% of `animid`
  values resolve, and all 46 entities with a bone list have indices `0..n-1`
  exactly matching their mesh's `bone_count`.
- The chunk reader (`FUN_0058c800`) is **dual-mode**: the same grammar is
  serialised as either text or length-prefixed binary, selected by a context
  flag. That is why `.TXTMESH` and `.XBMESH` are the same data in two forms.
- `.xsh` (17 files, loose on disk not in ST2) — confirm shaders.
- `.rpl` — input stream or baked transforms?

**New leads:**

- `.ENT` entity files are **plain text** (node hierarchy, transforms, collision
  capsules, meshfile references) — a tokenizer, not a reverse-engineering job.
- The renderer is reachable: `FUN_005fa6d0` is the draw-submission path and
  calls straight into the D3D8 device vtable, which pins down the exact render
  states the port has to reproduce.
- Mesh material names resolve against the ST2 asset names at 99.4%, so the two
  formats cross-validate each other.
- **One name encoding covers the whole engine.** The 6-bit packing found in the
  ST2 index key is reused verbatim for ANMX node names, and mesh/material
  texture names are plain strings. There is no separate string table anywhere.
- **Every container follows the same memory-image pattern**: read the file
  whole, walk it converting embedded offsets to pointers, and overwrite a few
  fields with runtime state. Each format so far has had at least one field whose
  on-disk meaning differs from its post-load meaning, and each has been the
  easiest way to get that format wrong.
- `.XBMESH` supplies the bind pose (4x4 bone matrices) that `.ANMX` omits, and
  the two bind **by name hash, not index** — so the bone and node arrays are
  sized independently (40 vs 53 for a surfer).
- With ST2, XBMESH and ANMX done, the remaining Phase 2 surface is small:
  `.ENT` (plain text), `.xsh`, `.rpl`, `.SNMX`. Level geometry and terrain
  (`.BEACH`, `.TER`, `.WAVE`, `.SCN`, `.BREAK`) have not been looked at yet and
  are the real remaining bulk.
