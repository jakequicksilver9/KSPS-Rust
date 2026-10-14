# XBMESH — NGL mesh container

**Status: solved.** Reader, validator and OBJ exporter in `tools/xbmesh.py`;
`verify` reports **486/486 shipped files fully conformant, 216,339 vertices
checked** with no sampling.

Recovered entirely from `kspsOLD.exe`
(SHA-256 `0e454e4597ff52c50b45fd667d505a9f0e1edbb288ab3f71e9180a19a88f5c6d`) by
static analysis. No leaked source was consulted — see `ATTACK_PLAN.md` on the
clean-room rule.

`.XBMESH` is the **Xbox** variant of the NGL engine's mesh format; the binary
also names `gcmesh` (GameCube), `s2mesh` (PS2) and `.txtmesh`, so this work is
shared with the Xbox build. 487 files ship inside the `.ST2` stashes.

---

## 1. The format is a memory image, not a stream

`nglLoadMeshFile` (`FUN_005fce70`) does not parse the file field by field. It
reads the whole thing into one buffer and then walks it **adding the buffer's
base address to embedded offsets**, turning them into pointers in place. The
helpers are unmistakable:

```c
void fixup(int base, int record) {            // FUN_005fc590 / FUN_005fc5c0
  if (*(int *)(record + 0x14) != 0) *(int *)(record + 0x14) += base;
  if (*(int *)(record + 0x18) != 0) *(int *)(record + 0x18) += base;
}
```

So **the file is the in-memory struct**, and every "offset" in this document is
a plain byte offset from the start of the file. Two consequences:

- A zero offset means "no pointer", which is why each fixup is guarded.
- Several fields are *runtime* slots that the loader overwrites. Their on-disk
  values are build-machine residue and must be ignored — the same trap as the
  pointer slot in the ST2 index (`st2-format.md` §4).

For the Rust port this is good news: the layout is directly `#[repr(C)]`-able
and needs no decompression. Reading it is just bounds-checked casting.

## 2. File layout

```
header            (0x20 bytes)
mesh[0] ... mesh[n-1]       variable length, each carries its own size
skinned geometry blocks     skinned_count x 0x28
static  geometry blocks     static_count  x 0x28
index data                  u16 per index
vertex data                 stride from the owning mesh
```

Nothing is aligned or padded between regions; each mesh's own `size` field is
the stride to the next one, and the mesh array ends exactly where the geometry
blocks begin. The bone matrices, sections and materials of a mesh all live
*inside* that mesh's record.

## 3. Header (0x20 bytes)

| Offset | Type | Field | Notes |
|---|---|---|---|
| `0x00` | char[4] | `magic` | `"XBXM"`, checked with `strncmp` |
| `0x04` | u32 | `version` | must equal `0x305` |
| `0x08` | u32 | `mesh_count` | zero is rejected: "Mesh file contains no meshes" |
| `0x0C` | u32 | `skinned_count` | number of skinned geometry blocks |
| `0x10` | u32 | `static_count` | number of static geometry blocks |
| `0x14` | u32 | `skinned_offset` | → skinned geometry block array |
| `0x18` | u32 | `static_offset` | → static geometry block array |
| `0x1C` | u32 | — | zero in all 487 files |

The version check compares against a single constant at `0x69c5f4`
(`read_bytes`: `05 03 00 00`), so **`0x305` is the only version the shipped
game accepts**. See §9 for the one file that isn't.

`skinned_count`/`static_count` is how the format distinguishes rigs from props:
a skinned mesh has its blocks in the first array, a static one in the second.

## 4. Mesh record

Variable length. `size` at `+0x0C` is the stride to the next mesh.

| Offset | Type | Field | Notes |
|---|---|---|---|
| `0x00` | u32 | `flags` | see below |
| `0x04` | u32 | *owner* | **runtime**: back-pointer to the mesh file object |
| `0x08` | u32 | *next* | **runtime**: singly-linked list of loaded meshes |
| `0x0C` | u32 | `size` | total record size, including bones/sections/materials |
| `0x10` | char[32] | `name` | lowercase, zero-padded; e.g. `kellyslater000` |
| `0x30` | f32[3] | `center` | bounding-sphere centre |
| `0x3C` | f32 | `center_w` | `1.0` in all 491 meshes (homogeneous `w`) |
| `0x40` | f32 | `radius` | bounding-sphere radius |
| `0x44` | u32 | — | zero in all 491 meshes |
| `0x48` | u32 | — | zero in all 491 meshes (unused third array; it *is* fixed up) |
| `0x4C` | u32 | `bone_count` | 0 for a static mesh |
| `0x50` | u32 | `bone_offset` | → bone matrices, `bone_count` x 0x40 |
| `0x54` | u32 | `section_count` | |
| `0x58` | u32 | `section_offset` | → sections, `section_count` x 0x54 |
| `0x5C` | u32 | `vertex_stride` | 36 (static) or 44 (skinned) |

The bone array sits immediately at `mesh + 0x60` and the sections immediately
after it; both are asserted corpus-wide by `tools/xbmesh.py check()`.

### The bone matrices are bind matrices

Each bone is 0x40 bytes — a 4x4 float matrix, stored the way D3D does it:
row-major, row-vector convention, translation in the last row. For column-vector
maths (glam, OpenGL) reading the same 16 floats as *columns* performs the
transpose for free.

Each matrix maps **bone space to model space** — it is the bind matrix, not its
inverse. That direction matters: a skinning shader wants the inverse, and
getting it backwards produces a pose that is self-consistent at rest and tears
apart the moment anything rotates.

It was settled with ground truth the matrices play no part in producing: a
joint's origin must lie inside the cloud of vertices that bone moves, which the
skin weights define.

| reading | origins inside their own bone's vertices | worst error | bone lengths |
|---|---|---|---|
| the matrix's own translation | **40 of 40** | 0.045 m | median 0.096 m, max 0.418 m |
| `inverse(matrix).translation` | 2 of 40 | 1.097 m | 0.862 m clavicles, 1.063 m toes |

So `matrix.translation` is the joint origin in the vertex space, and the two
readings are told apart by anatomy: a 1.06 m toe bone is not a toe bone.

`FUN_005fa6d0` concatenates each matrix with the animated per-instance bone
array and then the object transform before drawing. Note that the draw path
alone does **not** settle the direction — the argument order of its matrix
multiply is inferred from stack setup, which is weaker evidence than the
containment test above.

Verified across 491 meshes: `center`/`radius` is a **conservative** bounding
sphere (no vertex outside) in 489 cases, the other two overshooting by 0.2%,
i.e. float slack. It is not the *minimal* sphere — median fill is 89% — so
treat it as a cull volume, not a measurement.

Known `flags` bits:

| Bit | Meaning |
|---|---|
| `0x100000` | "pointers already fixed up"; set by the loader, never on disk |
| `0x400000` | selects an alternate draw path; **not set in any shipped file** |

The remaining bits (`0x1`, `0x2`, `0x4`, `0x20`, `0x200`, `0x1000`, `0x1000000`)
vary per mesh and are not yet attributed.

## 5. Geometry block (0x28 bytes)

A vertex buffer plus an index buffer, shared by any number of sections.

| Offset | Type | Field |
|---|---|---|
| `0x00` | u32 | `vertex_offset` → vertex data |
| `0x04` | u32 | **runtime**: D3D vertex buffer handle |
| `0x08` | u32 | stride, used only by the unused `0x400000` path |
| `0x10` | u32 | `vertex_count` |
| `0x14` | u32 | `index_offset` → index data |
| `0x20` | u32 | **runtime**: D3D index buffer handle |
| `0x24` | u32 | `index_count` |

`0x0C`, `0x18` and `0x1C` are zero throughout. Only `0x00` and `0x14` are
fixup targets, which is what identifies them as the two data pointers.

Index data is **u16**. Every index in every file is `< vertex_count`.

## 6. Section (0x54 bytes)

A draw batch: one material over a contiguous slice of the index buffer.

| Offset | Type | Field | Notes |
|---|---|---|---|
| `0x00` | u32 | `geometry` | → a geometry block (fixup target) |
| `0x04` | u32 | `first_index` | |
| `0x08` | u32 | `index_count` | |
| `0x0C` | u32 | `material` | → material record (fixup target) |
| `0x10` | f32 | `radius` | bounding sphere, **radius first** here |
| `0x14` | f32[3] | `center` | |
| `0x20` | f32 | `center_w` | `1.0` in all 1,938 sections |
| `0x24` | u32 | `palette_size` | bones used by this section |
| `0x28` | u32 | `palette` | → u16[`palette_size`] (fixup target) |
| `0x2C` | u32 | — | **runtime**: render-state bits |
| `0x30` | u32 | — | unknown, no pattern found |
| `0x34` | u32 | — | unknown, no pattern found |
| `0x38` | u32 | — | **runtime**: draw callback (`FUN_005fa9a0`) |
| `0x40` | u32 | — | **runtime**: primitive type, set to 5 |
| `0x44` | u32 | — | **runtime**: zeroed |
| `0x48` | u32 | — | **runtime**: copy of `vertex_count` |
| `0x4C`, `0x50` | u32 | — | unknown; residue (`0x50` is often `1.0f`) |

Note the sphere field order is **reversed** relative to the mesh record. Both
were confirmed numerically rather than assumed: the section sphere is
conservative in **1,938/1,938** sections, exactly tight in 23.5%.

The sections of a file **tile** each geometry block's index range with no gap
and no overlap — checked in `check()`, and it holds for every file. Note that
in a multi-mesh file the sections of *different* meshes jointly tile one shared
block, so the check has to be global rather than per-mesh.

### How it draws

From the submit path `FUN_005fa6d0`:

```
SetStreamSource(0, geom.vertex_buffer, 0x2c)
SetIndices(geom.index_buffer, 0)
SetVertexShader(0x252)                       // FVF
DrawIndexedPrimitive(section[0x40], 0, geom.vertex_count,
                     section.first_index, section.index_count - 2)
```

`primCount = index_count - 2` with primitive type 5 means **triangle strips**.
Strips are stitched together with degenerate triangles, so a repeated index
means "emit nothing here"; `tools/xbmesh.py` drops those and flips the winding
on odd steps when unstripping.

FVF `0x252` = `XYZ | NORMAL | DIFFUSE | TEX2` = 12 + 12 + 4 + 8 + 8 = **44
bytes**, which is the runtime vertex the PC port builds. It is not the on-disk
vertex (§7) — the loader expands packed file vertices into it.

## 7. Vertex formats

Two strides, selected by `mesh.vertex_stride`. The first 36 bytes are
identical; skinning adds 8.

| Offset | Type | Field |
|---|---|---|
| `0x00` | f32[3] | position |
| `0x0C` | u32 | diffuse colour, D3DCOLOR (alpha in the high byte) |
| `0x10` | u32 | normal, **Xbox NORMPACKED3** |
| `0x14` | f32[2] | texture coordinates |
| `0x1C` | u32[2] | zero in every shipped vertex (reserved) |
| `0x24` | u8[3] | bone palette indices (stride 44 only) |
| `0x28` | u8[3] | blend weights out of 255 (stride 44 only) |

`NORMPACKED3` packs a unit normal into one u32 as x:11, y:11, z:10, signed and
normalised:

```python
x = sext11(w & 0x7ff) / 1023.0
y = sext11((w >> 11) & 0x7ff) / 1023.0
z = sext10((w >> 22) & 0x3ff) / 511.0
```

This was found empirically and then confirmed by brute force: decoded this way,
the value at `+0x10` is unit length for **100.0%** of all 216,339 vertices,
while a float3 at the same offset is unit length for 0%. No other slot in the
vertex comes close.

### Skinning

Three influences per vertex, no more: byte 3 of both `+0x24` and `+0x28` is
zero in all 132,584 skinned vertices. The weights sum to 255 (or 254/256,
exporter rounding) in every one. Distribution: 87,126 vertices use one bone,
37,295 use two, 8,163 use three.

The bone bytes are **not** mesh bone indices — they index the owning *section's*
palette, which maps them to the mesh bone array. `FUN_005fcb30` is explicit:

```c
for (i = first_index; i < first_index + index_count; i++) {
    v = indices[i];
    out = 0;
    for (k = 0; k < 3; k++)                    // three bytes, not four
        out |= palette[(vertices[v * 0x2c + 0x24] >> (k*8)) & 0xff] << (k*8);
    remap[v] = out;
}
```

The loader then writes `remap[v]` back over each vertex's `+0x24`, so **after
load the bytes mean something different than they do on disk**. A reader must
use the on-disk meaning; this is the single easiest way to get skinning wrong.

Spot-checking `KELLYSLATER.XBMESH` shows the palettes are real rig data:
`ks_rleg` uses bones `(37, 36)`, `ks_lleg` uses `(33, 32, 34)` — a symmetric
skeleton with the left leg at 32–35 and the right at 36–39.

## 8. Material (0xE0 bytes) and textures

| Offset | Type | Field |
|---|---|---|
| `0x00` | u32 | flags; bit `0x10 << i` means texture slot `i` is used |
| `0x18` | — | texture slot 0 (0x28 bytes) |
| `0x40` | — | texture slot 1 |
| `0x68` | — | texture slot 2 |
| `0x90` | — | texture slot 3 |

Each slot is a 40-byte record beginning with a 32-byte name, then two u32s at
`+0x20` and `+0x24`. `nglLoadTexture` (`FUN_005fb740`) takes the name, tries
four extensions in turn, and on failure **clears the slot's flag bit** so the
material silently renders untextured.

The names are extension-less and lowercase, and resolution has two wrinkles
the shipped data forces.

**A texture is usually not in the stash that references it.** At runtime the
engine has several stashes open at once and resolves against whatever is
loaded, so a fixed guess at a fallback list is not enough: searching a level's
own stash plus `COMMON`/`SYSTEM`/`FRONTEND` resolves only **75.4%** of slots.
Indexing every stash in the data directory — 2,323 distinct texture assets —
and applying the `.IFL` rule below reaches **1,885 of 1,897 (99.37%)**.

**`.IFL` is a list, not a pointer.** `KS_TRSO.IFL` contains

```
KS_T_TRSO.tga
KS_W_TRSO.tga
```

— the T-shirt and wetsuit torsos. That is the **outfit mechanism**, and it
explains the `_T_` / `_W_` / `_P_` infixes that run through every surfer stash
(T-shirt, wetsuit, and the frontend "personality" models). The list names the
authoring `.tga` while the shipped asset is a `.DDS`, so only the stem is
meaningful and the extension search has to be re-run on it. Keeping the `.tga`
extension is what made Kelly Slater's five body textures look missing.

The remaining 12 slots are **runtime-bound rather than unresolved**, and the
data says so clearly:

* `brdtop`, `brdbot`, `fnbld`, `fnbl`, `fnwhd` are referenced only by
  `SYSTEM.ST2!BOARD.XBMESH` and `BOARD_LO.XBMESH` — one generic surfboard
  shared by every character, carrying no other textures. Each character then
  supplies its own board art: **296 such entries ship**, as
  `MISC_SURFER_BRDTOP.IFL`, `BOOGIEBOARDER1BRDTOP.DDS` and so on. The prefix
  is not even punctuated consistently between those two, which is what you
  would expect from a string concatenated per entity at load time.
* `picture_image4` and `wetsuit03` are referenced by two frontend panels and
  exist nowhere in the data, so they are supplied by the UI layer.

**Only one texture slot is ever used.** Of 1,938 distinct materials, 1,897 use
exactly slot 0 and 41 use none; slots 1–3 are unused across the entire shipped
PC corpus, and no unflagged slot carries a name. Multitexturing is dead weight
for the port.

## 9. Verification

`python tools/xbmesh.py verify "<Game>/Data"` walks every `.ST2` and checks,
exhaustively rather than by sampling:

- magic, version, and `header+0x1c == 0`
- the mesh array ends exactly where the geometry blocks begin
- bones at `mesh+0x60`, sections immediately after the bones
- every section's geometry and material pointer resolves in range
- sections tile each geometry block's index range with no gap or overlap
- every index `< vertex_count`; vertex and index data inside the file
- every position finite; every normal unit length; every reserved slot zero
- no fourth bone slot; blend weights sum to 255
- every bone byte inside its section's palette; every palette entry a real bone
- both bounding spheres actually contain their geometry

Result: **486/486 conformant, 216,339 vertices checked.**

The 487th file, `ANTLEV1.ST2!GALAXY.XBMESH`, is **version `0x303`** and is the
only one. Since the loader accepts only `0x305`, the shipped engine prints
"Unsupported mesh file version" and refuses it — it is stale data that survived
into the release build, not a format variant to support.

### Geometry sanity

`KELLYSLATER.XBMESH` exports as 2,518 vertices / 3,898 triangles with a
bounding box of 1.226 x 1.612 x 0.490. Projected to ASCII it is an
unmistakable human figure in bind pose, bilaterally symmetric: **1.61 m tall
with a 1.23 m arm span.** Units are metres.

## 10. What this gives the Rust port

- **No decompression and no parsing.** Bounds-check the header, then treat the
  buffer as structs. Offsets become indices instead of pointers.
- **One vertex format with an optional skin tail**, and one primitive type.
- **Three-bone indexed skinning** with a per-section palette — small, fixed
  bone counts (40 for a surfer), so a uniform array per draw call is enough.
- **One texture per material.** No multitexture state to emulate.
- **Normals are packed**, so the unpack must be exact to match the original
  shading; `pack_normal`/`unpack_normal` are a verified round trip.
- Two code paths in the original are dead on PC and need no equivalent: the
  `0x400000` scratch-mesh draw path, and `FUN_004f5c50`, the vertex/index
  buffer registration hook, which is a bare `return 1`.

## 11. Still open

- Mesh `flags` bits other than `0x100000` and `0x400000`.
- Section `+0x30`, `+0x34`, `+0x4C`, `+0x50`: no pattern found; `+0x4C`/`+0x50`
  are probably residue beside the runtime fields.
- `mesh+0x44`/`+0x48` is a (count, pointer) pair the loader fixes up but which
  is zero in all 491 meshes — a feature nothing in the shipped data uses.
- The two u32s at `+0x20`/`+0x24` of each texture slot.
- How the loader expands a 36-byte file vertex into the 44-byte FVF vertex
  (`FUN_005fc5e0` / `FUN_005fc780`). Not needed to read the file, only to
  reproduce the original buffers byte for byte.

## 12. Evidence

All from the Ghidra 12.1.4 provider on `kspsOLD.exe` via REA.

| What | Where | Evidence ID |
|---|---|---|
| mesh/NGL string table | `search_strings "mesh"` | `ev_0079e3248dd8664e8cad04554c882e5e7fc27297221039f1683b8a771e92c1a9` |
| `Loading %s.xbmesh` xrefs | `xrefs 0x65e28c` | `ev_db1ab37cb47b18a20439832ef76a190f11a0b570479c84086d2ff07323c92ab7` |
| version-error xref | `xrefs 0x69d200` | `ev_526d406ed223a3b7c0e8a0b9e945cc26173a819a26b53f273718744c323290bd` |
| corruption-error xref | `xrefs 0x69d27c` | `ev_e06d42e769b29ca25a9a891ba171c976429621bafeae2ca03ef7c0b0cc159417` |
| loader identity | `resolve_containing_procedure 0x5fcea2` | `ev_5fcc54446cecabe613ca081ed82e3a2fca0810653d6be5b4f769a1e76449f956` |
| `nglLoadMeshFile` | `procedure_pseudo_code 0x5fce70` | `ev_9f734a885384b8462af9a3faab554af9cfe3ce2b6fa1bb7fc4525f9597bbf7cc` |
| pointer fixups, PC stub | `0x5fc590`, `0x5fc5c0`, `0x4f5c50` | `ev_7c7a260a69a043d970e3b8558d26cb16714853f8252819ea6806f12af067dcb4` |
| mesh fixup + per-mesh setup | `0x5fc940`, `0x5fcbd0` | `ev_1f1c26587dfa73a95c09674fc7307a0dcc4b757d53ff56c7023d89372bf97772` |
| draw entry, `nglLoadTexture` | `0x5fa9a0`, `0x5fb740` | `ev_96a168b36efe229c4a7fd7bb6284606855dbb0ad5d64116989dd0db77957eb25` |
| draw submission | `0x5fa6d0` | `ev_0a17bec9457ae514351a6153f51ea8268fae47e350fd09dfbbf85e71cf8e03a9` |
| accepted version constant | `read_bytes 0x69c5f4` | `ev_70aa3f0a0c0b34b0f994b54baf445b35a7700b2649c6f526215003b747082b3c` |
| bone palette remap | `0x5fcb30` | `ev_2ea11c4b4394fc74ca71101b0ef6043bf3a741998d0193da29a19a5c53385818` |
