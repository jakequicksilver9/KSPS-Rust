# ANMX — NGL skeletal animation

**Status: solved.** Reader and validator in `tools/anmx.py`; `verify` reports
**2,359/2,359 shipped files fully conformant, 108,254 nodes and 384,746 keys
checked** exhaustively.

Recovered entirely from `kspsOLD.exe`
(SHA-256 `0e454e4597ff52c50b45fd667d505a9f0e1edbb288ab3f71e9180a19a88f5c6d`) by
static analysis. No leaked source was consulted.

2,359 files ship inside the `.ST2` stashes — the largest asset class after
textures. A file carries **both the skeleton and the animation**: a tree of
named nodes, each with up to three keyframe streams.

---

## 1. Same memory-image pattern as XBMESH

The loader (`FUN_00409fb0`) reads the file whole and rewrites embedded offsets
into pointers in place, exactly like `nglLoadMeshFile`. It then **stamps `0x5A`
over byte 0**, turning `ANMX` into `ZNMX`, so a second load is detected and
skipped ("Revisited animation %s"). Every "offset" below is a byte offset from
the start of the file.

Two field kinds need care, both already familiar from ST2 and XBMESH:

- Each node's name is **overwritten at load** with a 16-bit hash of the decoded
  string. On disk it is the packed name; after load it is a hash. A reader must
  use the on-disk meaning.
- Each stream has a runtime cursor the loader initialises to point at the
  stream's own key data.

## 2. Node names reuse the ST2 key encoding

`FUN_0058b710` decodes a node name by taking 6 bits at a time starting at bit
58 and stepping down by 6, indexing a 64-entry alphabet table, over 4 words —
**the identical scheme and alphabet as the ST2 index key** (`st2-format.md` §5).
So `st2.unpack_name` decodes node names unchanged, and one encoding covers
asset paths and bone names across the whole engine.

All **108,254 node names decode cleanly (100%)**, and the vocabulary is an
ordinary humanoid rig:

```
<root>
  PELVIS
    SPINE -> SPINE1 -> SPINE2 -> NECK
      HEAD
      L_CLAVICLE -> L_UPPERARM -> L_FOREARM -> L_HAND
        L_FINGER0..L_FINGER4, each with two more joints (01, 02)
      R_CLAVICLE -> ...
    L_THIGH -> L_CALF -> L_FOOT
    R_THIGH -> R_CALF -> R_FOOT
```

53 nodes is the standard character rig (1,924 of 2,359 files); 2-node files are
board animations (`MAIN`, `BOARD`).

## 3. File layout

```
header        (0x20 bytes)
node[0..n-1]  (n x 0x40)
track records and key streams, interleaved, tiling the rest of the file
```

The records after the node array are laid out contiguously in the order the
nodes reference them. Verified: the tracks and streams **tile every file from
the end of the node array to EOF**, with no overlap and no gap beyond an
8-byte tail, in all 2,359 files.

## 4. Header (0x20 bytes)

| Offset | Type | Field | Notes |
|---|---|---|---|
| `0x00` | char[4] | `magic` | `"ANMX"`; becomes `"ZNMX"` after load |
| `0x04` | u32 | `version` | must equal `0x100` |
| `0x08` | u32 | — | `1` in all 2,359 files |
| `0x0C` | f32 | — | unattributed; `0.619215` in 2,046 files (see §8) |
| `0x10` | f32 | `duration` | seconds; 0.033 to 192.0 |
| `0x14` | u32 | `node_count` | |
| `0x18` | u32 | `rig_id` | skeleton identity — only **18 distinct values** |
| `0x1C` | u32 | `anim_id` | 1,132 distinct values over 2,359 files |

`rig_id` having just 18 values across the whole corpus, clustered by node
count, identifies it as the **skeleton** id rather than the animation's. That
matches the engine's own checks, "Animation ID mismatch %08X vs %08X" and
"anim_id mismatch; could not construct animation for entity": an animation is
refused if its rig does not match the entity's.

`duration` equals each track's own duration in 2,306 of 2,359 files, so the two
are *not* interchangeable — the per-track value is the authoritative one and is
what `verify` checks the last key against.

## 5. Node (0x40 bytes)

| Offset | Type | Field | Notes |
|---|---|---|---|
| `0x00` | u64[4] | `name` | 6-bit packed, ST2 encoding; **overwritten at load** |
| `0x20` | u32 | `first_child` | node **index**, 0 = none |
| `0x24` | u32 | `next_sibling` | node **index**, 0 = none |
| `0x28` | u32 | `track` | byte offset to the track record |
| `0x2C` | u32 | `second` | a second record the loader fixes up — **always 0** |
| `0x30` | — | — | 16 bytes, zero |

The hierarchy is **first-child / next-sibling**, and the links are array
indices, not byte offsets — the loader converts them with
`node + index * 0x40 + 0x20`. Index 0 can safely mean "none" because node 0 is
always the root. Verified: the tree **reaches every node with no cycles in all
2,359 files**.

`node + 0x2C` points at a second kind of record that the loader handles and
that nothing in the shipped data uses — zero in all 108,254 nodes, so that
branch is dead code for the port.

## 6. Track record (0x14 bytes)

| Offset | Type | Field |
|---|---|---|
| `0x00` | f32 | `duration` for this node's streams |
| `0x04` | u32 | root marker: `1` on node 0, `0` elsewhere |
| `0x08` | u32 | → position stream, 0 = none |
| `0x0C` | u32 | → rotation stream, 0 = none |
| `0x10` | u32 | → scale stream, 0 = none |

The `+0x04` flag is `1` on node 0's track and `0` on every other track in all
2,359 files, so it marks the root rather than carrying per-track state.

The channel order comes from the engine's own debug dumper (`FUN_0040c9d0`,
which writes `animation.txt`), whose format strings are `quaternion`,
`start_quaternion`, `position`, `start_position`, `scale`, `start_scale`.

## 7. Streams and keys

```
+0x00 u32   key count
+0x04 u32   runtime cursor; the loader points it at +0x08
+0x08 ...   keys
```

Each key is a time in seconds followed by its value, so key sizes are fixed per
channel:

| Channel | Value | Key size |
|---|---|---|
| position | f32[3] | 16 |
| rotation | f32[4] quaternion | 20 |
| scale | f32[1] uniform | 8 |

Scale being a single float is worth noting: the runtime expands it to a vector,
which is why the debug dumper prints scale as `sqrt(x*x + y*y + z*z)`.

Verified over all 384,746 keys:

- **365,368 rotation keys, not one of them a non-unit quaternion** — worst
  deviation `1.16e-07`, i.e. float32 rounding. This is what pins the channel
  order and key layout; nothing else would produce unit quaternions.
- Every stream starts at time `0.0`, times are non-decreasing, and the last key
  lands exactly on the track's duration. Zero exceptions.
- Every position component finite and within range.

Channel usage is lopsided: rotation on **108,254** nodes (all of them),
position on 5,162, scale on 1,115. A skeleton animates by rotation; translation
is almost entirely root motion. In a 53-node character animation it is
typically the root and `PELVIS` that carry position.

## 8. What this file does *not* contain

A node whose position channel is absent is not animated on it at all, and the
file carries **no rest pose**. The missing translation comes from the bind
matrices inside the companion `.XBMESH` (`xbmesh-format.md` §4), which is why
those are 4x4 matrices rather than rotations.

### Posing a skeleton, end to end

Established by measurement, and verified by the result being a recognisable
trick rather than by any single statistic:

1. `bind_world[i]` is the mesh's bone matrix directly; the shader's inverse
   bind is its inverse.
2. `rest_local[i] = inverse(bind_world[parent]) * bind_world[i]`, using the
   parent from the entity file.
3. The clip's rotation **replaces** the rest rotation; position and scale
   replace theirs only where those channels exist, which is rare.
4. Quaternions are scalar-first and **conjugated** for column-vector maths, for
   the same reason the matrices transpose: the file is written for D3D's
   row-vector convention.
5. Compose down the hierarchy, then `skin[i] = world[i] * inverse_bind[i]`.

Residual: 99th-percentile edge stretch 1.91 and a 6.4x worst case, so some
joint distortion remains. Structurally this is right — before the bind
direction was corrected the same figures were 35x-88x and 112x — but it is not
finished.

A useful negative result: the ANMX root node above `PELVIS` carries its own
rotation and position, and including it changes nothing measurable. A transform
at the root cannot alter relative edge lengths, so it is not a candidate for
the residual.

The mesh has 40 bones, a character animation has 53 nodes, and the counts do
not have to agree. The loader hashes each node's decoded name, but the
correspondence is not inferred at runtime — it is **declared in the entity's
`.ENT` file**, where each node carries both an `animid` (this ANMX node's name)
and a `bone` (an index into the mesh's bone array). See `text-formats.md` §7a;
across the corpus 99.7% of `animid` values name a real ANMX node, and every one
of the 46 entities with a bone list has exactly `0..n-1` matching its mesh's
own `bone_count`. Animation nodes with no `bone` — the finger joints, for
instance — simply drive nothing in the skin.

`header+0x0C` stays unattributed. The constant `0.619215` across 2,046 files
makes it a per-rig rather than per-animation quantity; the string "Animation
'%s' Does not appear to have a floor offset!" is a candidate reading, but
nothing observed confirms it.

## 9. Verification

`python tools/anmx.py verify "<Game>/Data"` checks, exhaustively:

- magic, `version == 0x100`, `header+0x08 == 1`
- every node name decodes; both tree links in range; `node+0x2C` is zero
- the root flag is set on node 0's track and on no other
- tracks and streams tile the file with no overlap and no trailing slack
- the tree reaches every node exactly once, with no cycles
- every stream starts at 0, times non-decreasing, last key on the duration
- every rotation key a unit quaternion; every position finite

Result: **2,359/2,359 conformant, 108,254 nodes and 384,746 keys checked.** No
file is rejected and no version other than `0x100` exists — unlike XBMESH,
which had one stale file.

## 10. What this gives the Rust port

- **No decompression, no bit packing in the keys.** Plain f32 times and values;
  the only packing is the node name, and that decoder already exists.
- **Three channels, fixed key sizes, uniform scale.** Sampling is linear
  interpolation plus shortest-arc nlerp for rotation.
- **Rotation-dominant data**: a pose evaluator only needs translation for a
  handful of nodes, with the rest coming from the mesh bind pose.
- **Bind by name hash**, so node and bone arrays can be sized independently.
- Dead on PC and needing no equivalent: the `node+0x2C` second record, and the
  `ZNMX` re-load guard.

## 11. Still open

- `header+0x0C` (§8).
- `header+0x1C` (`anim_id`) is not unique per file — 1,132 values over 2,359
  files — so it is a hash with collisions, or shared between related clips.
- The 16 zero bytes at `node+0x30`.
- Whether the up-to-8-byte tail after the last stream is padding or a count.
- `.SNMX` (2 entries, `levels\frontend\animations\NewFE_Camera.SNMX`) is
  presumably the scene/camera sibling of this format; untouched so far.

## 12. Evidence

All from the Ghidra 12.1.4 provider on `kspsOLD.exe` via REA.

| What | Where | Evidence ID |
|---|---|---|
| `.anmx` string set | `search_strings "anmx"` | `ev_3faf773716a8c1b745da756b493224a2c5b1a1f33ee3e4decac96bb835fd3b0f` |
| animation string set | `search_strings "animation"` | `ev_28e9149012dc482ab9ff28b6dcf4fd8b0c3797b651c33f213d478313d5821006` |
| magic-check xref | `xrefs 0x65c2f4` | `ev_a1f17b3305bdfde47835adfcaa4f8452d0891fa1cbfd0e30d1997ce30964aaa4` |
| loader identity | `resolve_containing_procedure 0x409fe8` | `ev_0d6de6a7c11a0ccf6e51fd73e0251ec0540cdddca9bd1ca66c64dca8d4cde427` |
| the loader / fixup pass | `batch_decompile 0x409fb0` | `ev_3dcf11db68fdea8d032604a630f99cacf6d30755ca139d29b8d87cfe8e82f553` |
| packed-name decoder | `batch_decompile 0x58b710` | `ev_b6e74e1d83c7a364521168d4cd974e974bca7ac695b437fac26eb3b88c0f7f4e` |
| loader callers | `procedure_callers 0x409fb0` | `ev_b671153b6e87aa48771062c534af14a955205827a6c559fb9b4297b5bd49c867` |
| `animation.txt` dumper xrefs | `xrefs 0x65c510`, `0x65c524` | `ev_776867df4cfbc9ef976e7c1a8da82bc8b63db3532375d6bf9467d508ba409d1c`, `ev_806367a66d1cd078df65acad89c0174983b94af239c88e6303ba66b7a0b9e37b` |
| dumper identity | `resolve_containing_procedure 0x40ca05` | `ev_0767fd29addcbf2944c659d194044ed08f8cabba39b1134bf103254cb9fff138` |
| the channel-naming dumper | `batch_decompile 0x40c9d0` | `ev_24903f6c44eb34c55237948fc4ad6aa10b040ec410678dce46238ce13abd83bc` |
