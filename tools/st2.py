"""ST2 stash container reader / extractor.

Format recovered from `kspsOLD.exe` (SHA-256 0e454e45...f5c6d) by static
analysis only -- see docs/st2-format.md for the evidence trail.

Usage:
    python st2.py info    <file.st2> [...]        # header + entry summary
    python st2.py list    <file.st2>              # one line per index entry
    python st2.py extract <file.st2> <outdir>     # write every entry's payload
    python st2.py find    <file.st2> <name>       # look an asset up by path
    python st2.py verify  <data-root>             # corpus-wide invariant check
"""

import os
import struct
import sys

HEADER_SIZE = 64
ENTRY_SIZE = 64
MAGIC = 0x5AFE
REVISION = 4
GUARD = 0xDEADF00D

# The 6-bit packing alphabet, lifted verbatim from the encoder at 0x58b630.
# Codes are 1-based: code c means ALPHABET[c - 1]; code 0 is unused padding.
ALPHABET = "1234567890 _:\"'ABCDEFGHIJKLMNOPQRSTUVWXYZ()[]<>=+-*/%&|!#$?.,;\\"
CHARS_PER_WORD = 10          # 10 chars x 6 bits = 60 bits, + a 4-bit count
MAX_NAME = 40                # 4 words x 10 chars; the engine rejects longer


def unpack_name(key):
    """Decode a 4 x u64 packed key back into its asset path.

    Each u64 holds up to 10 characters at 6 bits each, character k at bit
    58 - 6k, with the number of characters in that word in the low 4 bits.
    The encoding is lossless apart from case: the alphabet is uppercase only.
    """
    out = []
    for word in key:
        count = word & 0xF
        if count == 0:
            break
        for k in range(count):
            code = (word >> (58 - 6 * k)) & 0x3F
            out.append(ALPHABET[code - 1] if 1 <= code <= len(ALPHABET) else "?")
    return "".join(out)


def pack_name(name):
    """Encode an asset path into a 4 x u64 key. Inverse of unpack_name()."""
    name = name.upper()
    if len(name) > MAX_NAME:
        raise ValueError("name too long (%d > %d): %r" % (len(name), MAX_NAME, name))
    words = []
    for base in range(0, MAX_NAME, CHARS_PER_WORD):
        chunk = name[base:base + CHARS_PER_WORD]
        word = 0
        for k, ch in enumerate(chunk):
            try:
                code = ALPHABET.index(ch) + 1
            except ValueError:
                raise ValueError("character cannot be packed: %r in %r" % (ch, name))
            word |= code << (58 - 6 * k)
        words.append(word | len(chunk))
    return tuple(words)

_HEADER_FIELDS = (
    "index_offset", "magic", "revision", "index_entries", "index_entry_size",
    "stored_offset", "stored_size", "aram_offset", "aram_size",
    "temp_offset", "temp_size", "flags",
    "index_csize", "stored_csize", "temp_csize", "guard0", "guard1",
)
_HEADER_FMT = "<IHHIIIIIIIIIIIIII"

# byte@0x28. Labels inferred from the extensions that cluster under each value,
# not from any symbol in the binary.
TYPE_NAMES = {
    1: "script/text",
    3: "mesh",
    5: "animation",
    6: "texture",
    7: "unknown7",
}

# byte@0x29, as read by the lookup at 0x599670.
FLAG_STORED = 0x02           # clear => the payload lives in the temp region
FLAG_TOUCHED = 0x04          # set by the engine at lookup time, not on disk
FLAG_ABSOLUTE = 0x08         # offset is absolute rather than region-relative


class Header(dict):
    def __getattr__(self, name):
        try:
            return self[name]
        except KeyError:
            raise AttributeError(name)


class Entry:
    """One 64-byte index record."""

    __slots__ = ("index", "key", "offset", "size", "type", "flags",
                 "unknown2a", "size2", "name_tail")

    def __init__(self, index, raw):
        self.index = index
        self.key = struct.unpack_from("<4Q", raw, 0x00)
        self.offset, self.size = struct.unpack_from("<II", raw, 0x20)
        self.type = raw[0x28]
        self.flags = raw[0x29]
        self.unknown2a = struct.unpack_from("<H", raw, 0x2A)[0]
        # 0x2C is a runtime pointer slot: the loader zeroes it after copying
        # the record, so whatever is on disk there is build-machine garbage.
        self.size2 = struct.unpack_from("<I", raw, 0x30)[0]
        self.name_tail = raw[0x34:0x40].split(b"\0")[0].decode("latin1")

    @property
    def key_used(self):
        """Number of populated u64 key slots (the key is zero-terminated)."""
        return sum(1 for k in self.key if k)

    @property
    def name(self):
        """The asset's full path, decoded from the key. Uppercase."""
        return unpack_name(self.key)

    @property
    def region(self):
        """Which region holds this entry's payload: 'stored' or 'temp'."""
        return "stored" if self.flags & FLAG_STORED else "temp"

    def type_name(self):
        return TYPE_NAMES.get(self.type, "type%d" % self.type)

    def __repr__(self):
        return "<Entry %d %s %s off=%d size=%d %r>" % (
            self.index, self.type_name(), self.region, self.offset, self.size, self.name)


class Stash:
    """An open .ST2 file. Entry payloads live in the `stored` region."""

    def __init__(self, path):
        self.path = path
        self.file_size = os.path.getsize(path)
        self._f = open(path, "rb")
        self.header = Header(zip(
            _HEADER_FIELDS, struct.unpack(_HEADER_FMT, self._f.read(HEADER_SIZE))))
        self._f.seek(self.header.index_offset)
        index = self._f.read(ENTRY_SIZE * self.header.index_entries)
        self.entries = [Entry(i, index[i * ENTRY_SIZE:(i + 1) * ENTRY_SIZE])
                        for i in range(self.header.index_entries)]

    def close(self):
        self._f.close()

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()

    def read(self, entry):
        """Return an entry's payload bytes.

        The region is chosen the way the engine's lookup does it: bit 1 of
        flags selects `stored`, and its absence selects `temp`.
        """
        if entry.flags & FLAG_ABSOLUTE:
            base = 0
        elif entry.flags & FLAG_STORED:
            base = self.header.stored_offset
        else:
            base = self.header.temp_offset
        self._f.seek(base + entry.offset)
        return self._f.read(entry.size)

    def find(self, name):
        """Look up an entry by asset path, case-insensitively. None if absent."""
        key = pack_name(name)
        for e in self.entries:
            if e.key == key:
                return e
        return None

    def check(self):
        """Return a list of invariant violations; empty means fully conformant."""
        h, bad = self.header, []

        def want(cond, msg):
            if not cond:
                bad.append(msg)

        want(h.magic == MAGIC, "magic 0x%04x != 0x%04x" % (h.magic, MAGIC))
        want(h.revision == REVISION, "revision %d != %d" % (h.revision, REVISION))
        want(h.guard0 == GUARD and h.guard1 == GUARD, "guard words not 0xDEADF00D")
        want(h.index_entry_size == ENTRY_SIZE,
             "index_entry_size %d != %d" % (h.index_entry_size, ENTRY_SIZE))
        want(h.stored_offset == HEADER_SIZE,
             "stored_offset %d != %d" % (h.stored_offset, HEADER_SIZE))
        want(h.index_offset + h.index_entries * ENTRY_SIZE == self.file_size,
             "index does not end at EOF")
        want(h.stored_offset + h.stored_size == h.temp_offset,
             "temp region does not follow stored region")
        want(h.temp_offset + h.temp_size == h.index_offset,
             "index does not follow temp region")
        want(h.aram_size == 0, "aram_size %d != 0 (not a PC stash?)" % h.aram_size)
        want(h.flags == 0, "flags 0x%x != 0 (compressed stash?)" % h.flags)
        for e in self.entries:
            limit = h.stored_size if e.region == "stored" else h.temp_size
            if e.offset + e.size > limit:
                bad.append("entry %d (%r) runs past its %s region" % (e.index, e.name, e.region))
            if e.size != e.size2:
                bad.append("entry %d (%r) size %d != size2 %d"
                           % (e.index, e.name, e.size, e.size2))
            if "?" in e.name:
                bad.append("entry %d key does not decode to a name" % e.index)
        # Within a region, payloads must not overlap.
        for region, size in (("stored", h.stored_size), ("temp", h.temp_size)):
            spans = sorted((e.offset, e.size) for e in self.entries if e.region == region)
            end = 0
            for off, sz in spans:
                if off < end:
                    bad.append("overlapping payloads in %s region at %d" % (region, off))
                    break
                end = off + sz
        return bad


def _iter_st2(root):
    if os.path.isfile(root):
        yield root
        return
    for dirpath, _, names in os.walk(root):
        for n in sorted(names):
            if n.lower().endswith(".st2"):
                yield os.path.join(dirpath, n)


def cmd_info(paths):
    for path in paths:
        with Stash(path) as st:
            h = st.header
            print("=== %s (%d bytes)" % (os.path.basename(path), st.file_size))
            print("  revision %d, %d entries x %d bytes, index at 0x%x"
                  % (h.revision, h.index_entries, h.index_entry_size, h.index_offset))
            print("  stored  %10d .. %-10d (%d bytes)"
                  % (h.stored_offset, h.stored_offset + h.stored_size, h.stored_size))
            print("  temp    %10d .. %-10d (%d bytes)"
                  % (h.temp_offset, h.temp_offset + h.temp_size, h.temp_size))
            counts = {}
            for e in st.entries:
                counts[e.type_name()] = counts.get(e.type_name(), 0) + 1
            print("  types: " + ", ".join("%s=%d" % kv for kv in sorted(counts.items())))
            regions = {}
            for e in st.entries:
                regions[e.region] = regions.get(e.region, 0) + 1
            print("  payloads: " + ", ".join("%s=%d" % kv for kv in sorted(regions.items())))
            problems = st.check()
            print("  invariants: " + ("OK" if not problems else "; ".join(problems)))


def cmd_list(paths):
    for path in paths:
        with Stash(path) as st:
            print("# %s" % path)
            print("%-5s %-12s %-7s %10s %10s %s"
                  % ("idx", "type", "region", "offset", "size", "name"))
            for e in st.entries:
                print("%-5d %-12s %-7s %10d %10d %s"
                      % (e.index, e.type_name(), e.region, e.offset, e.size, e.name))


def cmd_extract(path, outdir):
    os.makedirs(outdir, exist_ok=True)
    written = 0
    with Stash(path) as st:
        for e in st.entries:
            # Names are flat and already unique within a stash; keep the index
            # as a prefix so output order matches the index.
            safe = "".join(c if c.isalnum() or c in "._-" else "_" for c in e.name)
            with open(os.path.join(outdir, "%04d_%s" % (e.index, safe)), "wb") as out:
                out.write(st.read(e))
            written += 1
    print("extracted %d entries from %s to %s" % (written, os.path.basename(path), outdir))


def cmd_find(path, name):
    with Stash(path) as st:
        e = st.find(name)
        if e is None:
            print("%r not found in %s" % (name, os.path.basename(path)))
            return 1
        print("%r -> %r" % (name, e))
        print("  key: %s" % " ".join("%016x" % k for k in e.key))
        print("  first 16 payload bytes: %s" % st.read(e)[:16].hex())
    return 0


def cmd_verify(root):
    files = ok = 0
    entries = 0
    problems = []
    for path in _iter_st2(root):
        files += 1
        with Stash(path) as st:
            entries += len(st.entries)
            bad = st.check()
            if bad:
                problems.append((path, bad))
            else:
                ok += 1
    print("%d/%d ST2 files fully conformant, %d index entries checked" % (ok, files, entries))
    for path, bad in problems[:20]:
        print("  %s: %s" % (os.path.basename(path), "; ".join(bad[:3])))
    return 0 if ok == files else 1


def main(argv):
    if len(argv) < 3:
        print(__doc__.strip())
        return 2
    cmd, args = argv[1], argv[2:]
    if cmd == "info":
        cmd_info(args)
    elif cmd == "list":
        cmd_list(args)
    elif cmd == "extract":
        if len(args) != 2:
            print("extract needs <file.st2> <outdir>")
            return 2
        cmd_extract(args[0], args[1])
    elif cmd == "find":
        if len(args) != 2:
            print("find needs <file.st2> <asset name>")
            return 2
        return cmd_find(args[0], args[1])
    elif cmd == "verify":
        return cmd_verify(args[0])
    else:
        print("unknown command %r" % cmd)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
