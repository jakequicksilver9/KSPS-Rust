# ST2 ("stash") container format

**Date:** 2026-10-13
**Status:** **Solved.** Header, index, payload addressing and asset names all
recovered and corpus-verified. No unknowns remain on the critical path.
**Source of truth:** `kspsOLD.exe`, SHA-256 `0e454e4597ff52c50b45fd667d505a9f0e1edbb288ab3f71e9180a19a88f5c6d`
(the authentic 2003 build — see `recon.md` §1). Static analysis only, via REA/Ghidra 12.1.4.
**Reference implementation:** `tools/st2.py` (`info` / `list` / `extract` / `find` / `verify`).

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

Both are referenced from two sibling functions. `FUN_00597c60` is the stash
loader, and it opens with a debug block that prints **every header field by
name**:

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

The index-entry semantics came from the other side of the API: `FUN_00599670`
is the lookup, and it shows exactly how a record is turned into a pointer. The
name encoding came from `FUN_0058b630`, reached from the file-open wrapper at
`FUN_0058bce0`.

Per-stash state is an array of `0x2E8`-byte slots indexed by stash id
(`STASH_SURFER` and friends). The byte at slot offset `0x40`, immediately past
the header copy, is set to 1 once loading succeeds — that is the flag behind
`stash::is_stash_open`. Lookups walk stash ids from 10 down to 0, so a
later-loaded stash shadows an earlier one.

---

## 2. File layout

Four regions, strictly contiguous, in this order:

```
0x00        +0x40                  stored_offset+stored_size   temp_offset+temp_size
 +-----------+----------------------+---------------------------+----------------------+ EOF
 |  header   |   stored  (payloads) |   temp  (payloads)        |   index (TOC)        |
 |  64 bytes |   stored_size        |   temp_size               |   entries x 64       |
 +-----------+----------------------+---------------------------+----------------------+
```

The index is **last**, not first. **Both** `stored` and `temp` hold entry
payloads; which one an entry uses is a flag on the entry (§4).

## 3. Header (64 bytes)

| Offset | Type | Field | Observed |
|---|---|---|---|
| `0x00` | u32 | `index_offset` | Start of the index. Always `EOF − entries×64`. |
| `0x04` | u16 | `magic` | **`0x5AFE`** in 209/209 |
| `0x06` | u16 | `revision` | **`4`** in 209/209 |
| `0x08` | u32 | `index_entries` | 7–685 |
| `0x0C` | u32 | `index_entry_size` | **`64`** in 209/209 |
| `0x10` | u32 | `stored_offset` | **`64`** in 209/209 (payloads start right after the header) |
| `0x14` | u32 | `stored_size` | Size of the stored region |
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
| `0x00` | u64 × 4 | `key` — the asset path, 6-bit packed (§5) | **Observed** |
| `0x20` | u32 | `offset` — payload start, relative to its region's base | **Observed** |
| `0x24` | u32 | `size` — payload size in bytes | **Observed** |
| `0x28` | u8 | `type` — asset class, one of 1, 3, 5, 6, 7 | Observed; labels inferred |
| `0x29` | u8 | flags — **region selector**, see below | **Observed** |
| `0x2A` | u16 | unknown | Unresolved (benign) |
| `0x2C` | u32 | runtime pointer slot | **Observed** — the loader zeroes it right after copying the record, so the on-disk value is build-machine residue and must be ignored |
| `0x30` | u32 | `size` again — equal to `0x24` in all 12,761 entries | **Observed** |
| `0x34` | 12 B | lowercase name fragment, NUL-padded | Debug aid only — see §5 |

### Payload addressing

The lookup at `FUN_00599670` resolves a record to a pointer like this:

```c
base = stored_buffer[stash];
if ((rec[0x29] & 8) == 8) base = 0;              // offset is absolute
if ((rec[0x29] & 2) != 2)  base = temp_buffer[stash];   // temp, not stored
rec[0x29] |= 4;                                   // mark as touched
*out_ptr  = rec[0x20] + base;
*out_size = rec[0x24];
```

So `byte@0x29` is the **region selector**:

| Bit | Meaning |
|---|---|
| `0x02` | set → payload is in `stored`; **clear → payload is in `temp`** |
| `0x04` | "touched", set by the engine at lookup time; never meaningful on disk |
| `0x08` | `offset` is absolute rather than region-relative (not seen in shipped files) |

In the shipped data `0x29` is only ever `1` or `3`, and it tracks `type`
exactly: every `type == 1` (script/text) entry has `0x29 == 1` and therefore
lives in **temp**; every other type has `0x29 == 3` and lives in **stored**.

**This is easy to get wrong.** Reading everything from `stored` appears to work
— DDS entries still validate, because they are all `stored` — but silently
returns garbage for every script and text asset. Two checks catch it:

- Of the **5,407** entries whose name ends in `.DDS`, **5,407** have the `DDS `
  magic exactly at `stored_offset + offset`. Zero misses.
- Splitting entries by the region bit makes payload **overlaps drop to zero** in
  both regions across all 209 files (83 apparent overlaps before). Temp payloads
  then read as the text they are: `"NEWENT"`, `nome`, `Pnl\0`, `soun`, `//`.

`max(offset + size)` equals `stored_size` exactly in 206/209 files and
`temp_size` exactly in 123/209; the remainder have a little trailing slack.
Gaps between payloads are ordinary alignment padding.

### The type byte

Counts across the full corpus, with labels inferred from the recovered
extensions that cluster under each value:

| `type` | Count | Region | Extensions | Inferred meaning |
|---|---|---|---|---|
| 1 | 1,175 | temp | `.TXT`, `.ENT`, `.ENX`, `.PANEL`, `.FON` | script / text / entity definition |
| 3 | 487 | stored | `.XBMESH` | mesh (note *xb* — the PC port reuses the Xbox mesh format) |
| 5 | 2,359 | stored | `.ANMX` | animation |
| 6 | 8,738 | stored | `.DDS`, `.IFL` | texture |
| 7 | 2 | stored | `.SNMX` | unknown |

## 5. The key is the asset path, not a hash

`FUN_0058b630` builds the key from a filename, and it is **not a hash** — it is
a reversible 6-bit packing. The alphabet is a literal in the binary:

```
1234567890 _:"'ABCDEFGHIJKLMNOPQRSTUVWXYZ()[]<>=+-*/%&|!#$?.,;\
```

63 characters, so codes are 1-based: code *c* means `ALPHABET[c-1]`, and code 0
is unused. A character outside the alphabet trips a
`Character cannot be packed: %c` assert.

Each of the four u64 words holds **up to 10 characters at 6 bits each**,
character *k* at bit `58 − 6k` (so character 0 occupies the top 6 bits), with
**the number of characters in that word in the low 4 bits**. Ten characters
times six bits is 60, leaving exactly the 4 bits the count needs. Four words
give a 40-character limit, which is why the open wrapper rejects any path of
length `>= 0x29`.

Decoding stops at the first word whose count is zero, which is what makes the
key look "zero-terminated".

```python
def unpack_name(key):
    out = []
    for word in key:
        count = word & 0xF
        if count == 0:
            break
        for k in range(count):
            out.append(ALPHABET[((word >> (58 - 6*k)) & 0x3F) - 1])
    return "".join(out)
```

The encoding is lossless apart from case — the alphabet is uppercase only, so
lookup is case-insensitive.

**All 12,761 keys in the corpus decode to clean names. Zero failures.**
Recovered lengths run 6–33 characters, comfortably inside the 40-char limit,
and the extensions are exactly what the asset census predicted:

```
DDS 8439   ANMX 2359   XBMESH 487   ENT 432   TXT 310   IFL 298
BREAK 95   PANEL 39    BEACH 33     WAVE 27   SX 26     SCN 26   TER 26
```

Real examples: `IGO_ICON_TRIANGLE.DDS`, `LEGAL_TEXT_XBOX_FR.TXT`,
`HANDWRITTEN.FON`, `KELLYSLATER.XBMESH`, `KS_BIO_INTRO_FR.TXT`.

The 12-byte field at `0x34` is a lowercased fragment of the same name. It
matches the tail of the decoded name for only 63% of entries, so it is a
debugging convenience and nothing more. **The key is the identity**, and now
also the name.

## 6. Open questions

Nothing blocking remains. What is left is cosmetic:

1. `0x2A` (u16) — purpose unknown. Ignorable for reading.
2. `type 7` — only two instances in the whole corpus, both `.SNMX`.
3. Whether `0x29 & 8` (absolute offsets) is ever used by a non-PC build.

## 7. Downstream findings

- `.ENT` entity files are **plain text** — node hierarchy, 4×3 transforms,
  `conglom` / `collide` / `capsule` / `meshfile` keywords. No parser to reverse,
  just a tokenizer.
- `.XBMESH` is the Xbox mesh format, so mesh work is shared with the Xbox build
  rather than being PC-specific.

## 8. Reproducing

```
python tools/st2.py verify  "Kelly Slater's Pro Surfer/Game/Data"
python tools/st2.py info    "Kelly Slater's Pro Surfer/Game/Data/LEGAL.ST2"
python tools/st2.py list    "Kelly Slater's Pro Surfer/Game/Data/SURFERS/KELLYSLA.ST2"
python tools/st2.py find    "Kelly Slater's Pro Surfer/Game/Data/LEGAL.ST2" igo_icon_triangle.dds
python tools/st2.py extract "Kelly Slater's Pro Surfer/Game/Data/LEGAL.ST2" out/
```

`verify` checks the header invariants, per-region bounds, `size == size2`,
name decodability and intra-region non-overlap. It currently reports
**209/209 ST2 files fully conformant, 12,761 index entries checked**.

## 9. Evidence

Ghidra 12.1.4 via REA, target SHA-256 `0e454e45…f5c6d`:

| Evidence ID | Operation |
|---|---|
| `ev_88aa3ded65ac4c6bce32e2514f2f61ee3b6a94df02d3c0df85a02c249f52a0a1` | `search_strings "stash"` |
| `ev_e95c1349218c2d873e8e875c24b3114ef8c6c1f6836e3f8d9e0fd0f775edf2d6` | `search_procedures "stash"` (empty — no symbols) |
| `ev_24f4f9a520b832f33934025d5ed9365b669b252500121f1a6b513411212c1602` | `xrefs 0x682da8` |
| `ev_d406e6156c036e5ace761a207a3bfb100c484333e086b566d9fa1e539bc2a043` | `xrefs 0x682efc` |
| `ev_202aafd24e398c742dd3cc0c9ca9af9286e2805412d5cb426ff6a36e393bad03` | `xrefs 0x73767c` (tree root → lookup functions) |
| `ev_0415dcbd85c9f325f59c939902d5a6a52fa19634a00050156b03b19856c6ff73` | `procedure_pseudo_code 0x597c60` (loader) |
| `ev_ab81ea7530a4493389060bbc023807d94c8d7c9df5f9a1df2290ce0f45e59a01` | `procedure_pseudo_code 0x599670` (lookup / region selection) |
| `ev_bc705195274e80cfd268375ba955922b0e2fefb36d24b26bdb34f5010e086846` | `procedure_callers 0x599670` |
| `ev_5149de402cc6c5c7437ea0d46412e341d581909d6b92aaa3dfe48d48fe1f21ff` | `procedure_pseudo_code 0x58bce0` (file-open wrapper) |
| `ev_9cb0ab4b9db85da2fc8e378c50ec22cda2a8cdccedba91520598a515d3b0811a` | `procedure_pseudo_code 0x58b630` (**the name encoder**) |

Decompiler output is Ghidra's inference, not original source. Field *names* are
the developers' own, read out of the binary's format strings; field *meanings*
are confirmed against the 209-file corpus as described above.
