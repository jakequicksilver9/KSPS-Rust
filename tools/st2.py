"""ST2 stash container reader / extractor.

Format recovered from `kspsOLD.exe` (SHA-256 0e454e45...f5c6d) by static
analysis only -- see docs/st2-format.md for the evidence trail.

Usage:
    python st2.py info    <file.st2> [...]        # header + entry summary
    python st2.py list    <file.st2>              # one line per index entry
    python st2.py extract <file.st2> <outdir>     # write every entry's payload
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

_HEADER_FIELDS = (
    "index_offset", "magic", "revision", "index_entries", "index_entry_size",
    "stored_offset", "stored_size", "aram_offset", "aram_size",
    "temp_offset", "temp_size", "flags",
    "index_csize", "stored_csize", "temp_csize", "guard0", "guard1",
)
_HEADER_FMT = "<IHHIIIIIIIIIIIIII"

# byte@0x28. Labels inferred from the debug name tails that cluster under each
# value, not from any symbol in the binary.
TYPE_NAMES = {
    1: "script/text",
    3: "mesh",
    5: "animation",
    6: "texture",
    7: "unknown7",
}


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

    def type_name(self):
        return TYPE_NAMES.get(self.type, "type%d" % self.type)

    def __repr__(self):
        return "<Entry %d %s off=%d size=%d %r>" % (
            self.index, self.type_name(), self.offset, self.size, self.name_tail)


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
        """Return an entry's payload bytes."""
        self._f.seek(self.header.stored_offset + entry.offset)
        return self._f.read(entry.size)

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
            if e.offset + e.size > h.stored_size:
                bad.append("entry %d (%r) runs past stored region" % (e.index, e.name_tail))
            if e.size != e.size2:
                bad.append("entry %d (%r) size %d != size2 %d"
                           % (e.index, e.name_tail, e.size, e.size2))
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
            problems = st.check()
            print("  invariants: " + ("OK" if not problems else "; ".join(problems)))


def cmd_list(paths):
    for path in paths:
        with Stash(path) as st:
            print("# %s" % path)
            print("%-5s %-12s %10s %10s %5s %s"
                  % ("idx", "type", "offset", "size", "keys", "name tail"))
            for e in st.entries:
                print("%-5d %-12s %10d %10d %5d %s"
                      % (e.index, e.type_name(), e.offset, e.size, e.key_used, e.name_tail))


def cmd_extract(path, outdir):
    os.makedirs(outdir, exist_ok=True)
    written = 0
    with Stash(path) as st:
        for e in st.entries:
            tail = "".join(c if c.isalnum() or c in "._-" else "_" for c in e.name_tail)
            name = "%04d_%016x_%s" % (e.index, e.key[0], tail or "unnamed")
            with open(os.path.join(outdir, name), "wb") as out:
                out.write(st.read(e))
            written += 1
    print("extracted %d entries from %s to %s" % (written, os.path.basename(path), outdir))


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
    elif cmd == "verify":
        return cmd_verify(args[0])
    else:
        print("unknown command %r" % cmd)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
