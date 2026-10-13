# ST2 ("stash") container format

**Date:** 2026-10-13
**Status:** header fully decoded; index-entry layout decoded except three minor fields.
**Source of truth:** `kspsOLD.exe`, SHA-256 `0e454e4597ff52c50b45fd667d505a9f0e1edbb288ab3f71e9180a19a88f5c6d`
(the authentic 2003 build — see `recon.md` §1). Static analysis only, via REA/Ghidra 12.1.4.
**Reference implementation:** `tools/st2.py` (`info` / `list` / `extract` / `verify`).

All multi-byte values are little-endian. All 209 shipped `.ST2` files conform.

---

## 1. How this was recovered

`kspsOLD.exe` carries no symbol table — a literal search for `stash` across
procedures returned nothing. The names survive only inside format strings, so
the route in was the string table:

| String | Address |
|---|---|
| `Loading from stash file %s` | `0x682efc` |
| `new_guy = %s, stashid = %d, i = %d, index_entries = %d` | `0x682da8` |

Both are referenced from two sibling functions, `FUN_00597c60` and
`FUN_005988c0`. `FUN_00597c60` is the stash loader, and it opens with a debug
block that prints **every header field by name**:

```
magic = %11x  revision = %12u
header_size = %7u  index_entries = %8u
index_entry_size = %u  index_offset = ...
stored_offset = %8u  stored_size = %1...
temp_offset = %10u  temp_size = %12u
aram_offset = %10u  aram_size = %12u
```

Each `%u` argument is a load from `&DAT_00737634 + stash_id * 0x2E8`, and the
header is read in one call of 64 bytes into that same address. Mapping each
printed field to its load offset yields the layout below directly — the field
names are the developers' own, not guesses.

Per-stash state is an array of `0x2E8`-byte slots indexed by stash id
(`STASH_SURFER` and friends). The byte at slot offset `0x40`, immediately past
the header copy, is set to 1 once loading succeeds — that is the flag behind
`stash::is_stash_open`.

---

## 2. File layout

Four regions, strictly contiguous, in this order:

```
0x00        +0x40                  stored_offset+stored_size   temp_offset+temp_size
 +-----------+----------------------+---------------------------+----------------------+ EOF
 |  header   |   stored  (payloads) |   temp                    |   index (TOC)        |
 |  64 bytes |   stored_size        |   temp_size               |   entries x 64       |
 +-----------+----------------------+---------------------------+----------------------+
```

The index is **last**, not first.

## 3. Header (64 bytes)

| Offset | Type | Field | Observed |
|---|---|---|---|
| `0x00` | u32 | `index_offset` | Start of the index. Always `EOF − entries×64`. |
| `0x04` | u16 | `magic` | **`0x5AFE`** in 209/209 |
| `0x06` | u16 | `revision` | **`4`** in 209/209 |
| `0x08` | u32 | `index_entries` | 7–685 |
| `0x0C` | u32 | `index_entry_size` | **`64`** in 209/209 |
| `0x10` | u32 | `stored_offset` | **`64`** in 209/209 (payloads start right after the header) |
| `0x14` | u32 | `stored_size` | Size of the payload region |
| `0x18` | u32 | `aram_offset` | Equals `index_offset` on PC |
| `0x1C` | u32 | `aram_size` | **`0`** in 209/209 |
| `0x20` | u32 | `temp_offset` | Always `stored_offset + stored_size` |
| `0x24` | u32 | `temp_size` | Size of the temp region |
| `0x28` | u32 | `flags` | **`0`** in 209/209. Bit 0 = index compressed, bit 1 = stored compressed, bit 2 = temp compressed |
| `0x2C` | u32 | `index_csize` | Compressed size of index; `0` when uncompressed |
| `0x30` | u32 | `stored_csize` | Compressed size of stored region |
| `0x34` | u32 | `temp_csize` | Compressed size of temp region |
| `0x38` | u32 | guard | **`0xDEADF00D`** in 209/209 |
| `0x3C` | u32 | guard | **`0xDEADF00D`** in 209/209 |

`header_size` is not stored — the loader hardcodes 64 and prints the constant.

`aram` is GameCube Auxiliary RAM. The PC build keeps the fields and leaves them
empty, as it does with the `csize` fields: **`flags == 0` in every shipped PC
file, so the three compression paths are dead code for this port.** A reader
targeting the PC data set does not need a decompressor.

### Verified invariants (209/209 files)

- `magic == 0x5AFE`, `revision == 4`
- `guard0 == guard1 == 0xDEADF00D`
- `index_entry_size == 64`, `stored_offset == 64`
- `index_offset + index_entries × 64 == file_size` (exact, to the byte)
- `stored_offset + stored_size == temp_offset`
- `temp_offset + temp_size == index_offset`
- `aram_size == 0`, `flags == 0`

## 4. Index entry (64 bytes)

| Offset | Type | Field | Confidence |
|---|---|---|---|
| `0x00` | u64 × 4 | `key` — lookup key, zero-terminated | **Observed** |
| `0x20` | u32 | `offset` — payload start, **relative to `stored_offset`** | **Observed** |
| `0x24` | u32 | `size` — payload size in bytes | **Observed** |
| `0x28` | u8 | `type` — asset class, one of 1, 3, 5, 6, 7 | Observed; labels inferred |
| `0x29` | u8 | flags — only ever `1` (when `type==1`) or `3` | Unresolved |
| `0x2A` | u16 | unknown | Unresolved |
| `0x2C` | u32 | runtime pointer slot | **Observed** — the loader zeroes it right after copying the record, so the on-disk value is build-machine residue and must be ignored |
| `0x30` | u32 | `size` again — equal to `0x24` in all 12,761 entries | **Observed** |
| `0x34` | 12 B | short name, NUL-padded | Partial — see below |

### Payload addressing — proven

For every entry, the payload is `file[stored_offset + offset .. + size]`.

The decisive check: of the **5,407** entries across all 209 files whose name
field ends in `.dds`, **5,407 have the `DDS ` magic exactly at
`stored_offset + offset`. Zero misses.** Extracted payloads parse as valid DDS
with sensible dimensions (32×32 through 512×128). `size == size2` holds for all
12,761 entries, and no entry's extent runs past `stored_size`.

### The key

Four u64 slots, zero-terminated: 101 entries use one slot, 1,088 use two, 555
use three, 24 use all four. The loader compares keys by stepping through the
four slots and comparing each as a u64 (high word first, then low), and uses the
result to insert the record into a balanced binary tree — the 20-byte wrapper
nodes (`{left, right, parent, record*, colour}`) and the rebalancing on insert
are a textbook `std::map`. So the key is a hierarchy of hashes, most likely path
components, and the index's on-disk order is packing order, not sorted order.

**The hash function itself is not yet recovered.** This is the one remaining
blocker for name-based lookup: payloads extract cleanly today, but mapping
`"textures/left_1.dds"` to its 64-bit key needs the hashing routine
(`FUN_00599610` and neighbours are the candidates).

### The type byte

Counts across the full corpus, with labels inferred from the extensions that
cluster under each value:

| `type` | Count | Clusters with | Inferred meaning |
|---|---|---|---|
| 1 | 1,175 | `.txt`, `.ent`, `.panel` | script / text / entity definition |
| 3 | 487 | `.xbmesh` | mesh (note: *xb* — the PC port reuses the Xbox mesh format) |
| 5 | 2,359 | `.anmx` | animation |
| 6 | 8,738 | `.dds`, `.ifl` | texture |
| 7 | 2 | `.snmx` | unknown |

### The name field

`0x34` holds a short, NUL-padded name — `left_1.dds`, `arrow.dds`,
`circle.dds`, `triangle.dds` — but it is only 12 bytes and not every entry
carries clean text there. Some hold what is clearly the head of a longer build
path (`C:\ks_data\xb…`, truncated at 12), and others hold bytes that are not
text at all. Treat it as a debugging aid: good enough to recognise an asset,
never as the asset's identity. The key is the identity.

## 5. Open questions

1. **The key hash function.** The blocker for name-based lookup. Highest priority.
2. **What consumes the `temp` region.** Every one of the 12,761 entries addresses
   the *stored* region; nothing observed indexes `temp`, yet it holds 26 KB–490 KB
   per file. The loader reads it into its own buffer, so something must use it.
3. `0x29` and `0x2A` — `0x29` tracks `type` exactly (1 for `type==1`, else 3),
   which suggests a region or allocation-class selector rather than free flags.
4. Entries that share a payload offset. In `LEGAL.ST2`, entries 0 and 1 both
   start at offset 0 with different sizes (599 vs 4,224). Aliasing, nesting, or a
   mis-split field — unresolved, and it does not affect extraction.
5. `type 7` — only two instances in the whole corpus.

## 6. Reproducing

```
python tools/st2.py verify  "Kelly Slater's Pro Surfer/Game/Data"
python tools/st2.py info    "Kelly Slater's Pro Surfer/Game/Data/LEGAL.ST2"
python tools/st2.py extract "Kelly Slater's Pro Surfer/Game/Data/LEGAL.ST2" out/
```

`verify` currently reports **209/209 ST2 files fully conformant, 12,761 index
entries checked**.

## 7. Evidence

Ghidra 12.1.4 via REA, target SHA-256 `0e454e45…f5c6d`:

| Evidence ID | Operation |
|---|---|
| `ev_88aa3ded65ac4c6bce32e2514f2f61ee3b6a94df02d3c0df85a02c249f52a0a1` | `search_strings "stash"` |
| `ev_e95c1349218c2d873e8e875c24b3114ef8c6c1f6836e3f8d9e0fd0f775edf2d6` | `search_procedures "stash"` (empty — no symbols) |
| `ev_24f4f9a520b832f33934025d5ed9365b669b252500121f1a6b513411212c1602` | `xrefs 0x682da8` |
| `ev_d406e6156c036e5ace761a207a3bfb100c484333e086b566d9fa1e539bc2a043` | `xrefs 0x682efc` |
| `ev_9ff50d00e8c84972e010809e68fc79e0c942c243882ad7d17c7f8ce8278bb80a` | `resolve_containing_procedure 0x598057` |
| `ev_0415dcbd85c9f325f59c939902d5a6a52fa19634a00050156b03b19856c6ff73` | `procedure_pseudo_code 0x597c60` (the loader) |

Decompiler output is Ghidra's inference, not original source. Field *names* are
the developers' own, read out of the binary's format strings; field *meanings*
are confirmed against the 209-file corpus as described above.
