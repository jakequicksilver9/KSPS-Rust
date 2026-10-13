"""Readers for the engine's plain-text asset formats.

Most of what looked like unknown level data turns out to be text. This module
provides the shared tokeniser plus the readers and surveys that are currently
justified by the data -- see docs/text-formats.md, including what is *not*
solved yet.

Scope note: `.ENT` and friends use a keyword-driven grammar in which
`chunkend` terminates a variable-length list. There is no generic bracket
nesting, so a complete parser needs the engine's own schema (the entity loader
at 0x571140). `read_ent` therefore extracts the fields whose meaning is
unambiguous -- names, transforms, mesh references, collision primitives -- and
does not claim to model the whole grammar.

Usage:
    python ngltext.py census  <data-root>        # text vs binary, per extension
    python ngltext.py tokens  <file>             # tokenise and print
    python ngltext.py ent     <file.ent>         # extract an entity's structure
    python ngltext.py refs    <data-root>        # resolve meshfile references
    python ngltext.py wave    <file.wave>        # wave control grid
    python ngltext.py beach   <file.beach>       # beach wave table
"""

import collections
import os
import re
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import st2

# A token is a quoted string or a run of non-whitespace. `//` starts a comment
# and `;;` does too in .FON files; both run to end of line.
_TOKEN = re.compile(r'"[^"]*"|\S+')
_COMMENT = re.compile(r"(?://|;;)[^\n]*")

# Extensions that are plain text in every shipped file.
TEXT_EXTENSIONS = ("ENT", "IFL", "BREAK", "TXTMESH", "BEACH", "WAVE", "SX",
                   "SCN", "TER", "ICON", "CAM", "ENX", "FON")
# Of those, the ones using the keyword + `chunkend` grammar.
CHUNK_EXTENSIONS = ("ENT", "TER", "SCN", "SX", "TXTMESH", "ENX")

PRINTABLE = set(range(32, 127)) | {9, 10, 13}


def tokenize(text):
    """Split an NGL text asset into tokens, stripping comments.

    Quoted strings keep their quotes so a caller can tell `"terrain"` the
    string from `terrain` the keyword; use `unquote` to strip them.
    """
    if isinstance(text, bytes):
        text = text.decode("latin1")
    return _TOKEN.findall(_COMMENT.sub("", text))


def unquote(token):
    return token[1:-1] if len(token) >= 2 and token[0] == '"' else token


def is_number(token):
    try:
        float(token)
    except ValueError:
        return False
    return True


def read_ent(text):
    """Extract an entity's structure from a `.ENT` file.

    Returns a dict with `kind` ("NEWENT" or "PARTICLE"), `nodes` (name,
    transform, meshfile, visrep), `meshfiles` and `collision`. Keywords this
    reader does not model are collected under `other` so nothing is silently
    dropped.
    """
    tokens = tokenize(text)
    out = {"kind": None, "nodes": [], "meshfiles": [], "collision": [],
           "other": collections.Counter()}
    if not tokens:
        return out
    out["kind"] = "PARTICLE" if tokens[0] == "PARTICLE" else unquote(tokens[0])
    node = None
    i = 0
    while i < len(tokens):
        t = tokens[i]
        if t == "node":
            # `node` is followed by a quoted name.
            node = {"name": unquote(tokens[i + 1]) if i + 1 < len(tokens) else "",
                    "transform": None, "meshfile": None, "visrep": None}
            out["nodes"].append(node)
            i += 2
            continue
        if t == "po" and i + 12 < len(tokens):
            values = tokens[i + 1:i + 13]
            if all(is_number(v) for v in values):
                matrix = tuple(float(v) for v in values)
                if node is not None and node["transform"] is None:
                    node["transform"] = matrix
                i += 13
                continue
        if t == "meshfile" and i + 1 < len(tokens):
            name = unquote(tokens[i + 1])
            out["meshfiles"].append(name)
            if node is not None and node["meshfile"] is None:
                node["meshfile"] = name
            i += 2
            continue
        if t in ("sky", "entity", "conglom", "visrep"):
            if node is not None and node["visrep"] is None:
                node["visrep"] = t
            i += 1
            continue
        if t in ("collide", "capsule", "sphere", "box"):
            out["collision"].append(t)
            i += 1
            continue
        if t != "chunkend" and not is_number(t) and not t.startswith('"'):
            out["other"][t] += 1
        i += 1
    return out


def read_wave(text):
    """Read a `.wave` control grid. Returns (id, flag, width, height, rows)."""
    lines = [l.strip() for l in (text.decode("latin1")
                                 if isinstance(text, bytes) else text).splitlines()]
    lines = [l for l in lines if l]
    ident, flag = [p.strip() for p in lines[0].split(",")]
    width, height = (int(p) for p in lines[1].split(","))
    rows = []
    for line in lines[2:]:
        parts = [p.strip() for p in line.split(",")]
        rows.append((tuple(float(p) for p in parts[:3]),
                     tuple(int(p) for p in parts[3:])))
    return ident, int(flag), width, height, rows


def read_beach(text):
    """Read a `.beach` wave table.

    The file documents itself; the columns are
    `wave <score> <.wave> <.break> <wavedata> <scale> <duration> <?>`.
    """
    out = []
    for line in (text.decode("latin1") if isinstance(text, bytes) else text).splitlines():
        line = line.strip()
        if not line or line.startswith("//"):
            continue
        parts = line.split()
        if parts[0] != "wave":
            continue
        out.append({"score": parts[1], "wave": parts[2], "break": parts[3],
                    "wavedata": parts[4], "scale": float(parts[5]),
                    "duration": float(parts[6]),
                    "extra": parts[7:]})
    return out


def _iter_entries(root, extensions=None):
    """Yield (label, extension, bytes) for every asset under `root`."""
    for dirpath, _, names in os.walk(root):
        for name in sorted(names):
            path = os.path.join(dirpath, name)
            if name.lower().endswith(".st2"):
                with st2.Stash(path) as s:
                    for e in s.entries:
                        ext = e.name.rpartition(".")[2]
                        if extensions and ext not in extensions:
                            continue
                        yield "%s!%s" % (name, e.name), ext, s.read(e)


# -- commands ---------------------------------------------------------------

def cmd_census(root):
    stats = collections.defaultdict(lambda: [0, 0, 0, 0])
    for _label, ext, data in _iter_entries(root):
        good = sum(1 for b in data if b in PRINTABLE)
        row = stats[ext]
        row[0] += 1
        row[2] += len(data)
        row[3] += good
        if good == len(data):
            row[1] += 1
    print("%-9s %7s %10s %9s  verdict" % ("ext", "files", "all-text", "text %"))
    text_files = binary_files = 0
    for ext, (n, alltext, total, good) in sorted(stats.items(), key=lambda kv: -kv[1][0]):
        pct = 100.0 * good / total if total else 0.0
        if alltext == n:
            verdict = "plain text"
            text_files += n
        elif pct >= 90:
            verdict = "text, non-ASCII codepage"
            text_files += n
        else:
            verdict = "binary"
            binary_files += n
        print("%-9s %7d %10d %8.2f%%  %s" % (ext, n, alltext, pct, verdict))
    print("\n%d text entries, %d binary entries" % (text_files, binary_files))


def cmd_tokens(path):
    with open(path, "rb") as f:
        for i, t in enumerate(tokenize(f.read())):
            print("%5d  %s" % (i, t))


def cmd_ent(path):
    with open(path, "rb") as f:
        ent = read_ent(f.read())
    print("# %s -- %s" % (os.path.basename(path), ent["kind"]))
    for node in ent["nodes"]:
        print("  node %r visrep=%s meshfile=%r"
              % (node["name"], node["visrep"], node["meshfile"]))
        if node["transform"]:
            m = node["transform"]
            for r in range(3):
                print("       [%9.4f %9.4f %9.4f | %12.4f]" % tuple(m[r * 4:r * 4 + 4]))
    if ent["collision"]:
        print("  collision: %s" % collections.Counter(ent["collision"]).most_common())
    if ent["other"]:
        print("  unmodelled keywords: %s" % ent["other"].most_common(12))


def cmd_refs(root):
    """Resolve every `meshfile` reference against the meshes that exist."""
    import xbmesh
    declared = set()
    stems = set()
    for _label, ext, data in _iter_entries(root):
        stems.add("")
    for dirpath, _, names in os.walk(root):
        for name in sorted(names):
            if not name.lower().endswith(".st2"):
                continue
            with st2.Stash(os.path.join(dirpath, name)) as s:
                for e in s.entries:
                    stems.add(e.name.rpartition(".")[0].upper())
                    if not e.name.endswith(".XBMESH"):
                        continue
                    try:
                        mf = xbmesh.MeshFile(s.read(e), e.name)
                    except ValueError:
                        continue
                    for m in mf.meshes:
                        declared.add(m.name.upper())
    hit = 0
    missing = collections.Counter()
    for _label, ext, data in _iter_entries(root, ("ENT", "TER", "TXTMESH")):
        tokens = tokenize(data)
        for i, t in enumerate(tokens):
            if t == "meshfile" and i + 1 < len(tokens):
                name = unquote(tokens[i + 1]).upper()
                if name in declared or name in stems:
                    hit += 1
                else:
                    missing[name] += 1
    total = hit + sum(missing.values())
    print("%d mesh names declared inside .XBMESH files" % len(declared))
    print("%d meshfile references; %d resolve (%.1f%%)"
          % (total, hit, 100.0 * hit / total if total else 0.0))
    if missing:
        print("unresolved: %s" % missing.most_common(10))


def cmd_wave(path):
    with open(path, "rb") as f:
        ident, flag, width, height, rows = read_wave(f.read())
    print("# %s: id %s, flag %d, %dx%d grid, %d rows"
          % (os.path.basename(path), ident, flag, width, height, len(rows)))
    print("  rows == width*height: %s" % (len(rows) == width * height))
    xs = [r[0][0] for r in rows]
    ys = [r[0][1] for r in rows]
    zs = [r[0][2] for r in rows]
    for axis, values in (("x", xs), ("y", ys), ("z", zs)):
        print("  %s %10.3f .. %10.3f" % (axis, min(values), max(values)))
    print("  trailing integer fields per row: %d" % len(rows[0][1]))


def cmd_beach(path):
    with open(path, "rb") as f:
        for row in read_beach(f.read()):
            print("  score %-3s wave=%-12s break=%-12s data=%-12s scale=%-5s dur=%-5s %s"
                  % (row["score"], row["wave"], row["break"], row["wavedata"],
                     row["scale"], row["duration"], " ".join(row["extra"])))


def main(argv):
    if len(argv) < 3:
        print(__doc__.strip())
        return 2
    cmd, args = argv[1], argv[2:]
    handlers = {"census": cmd_census, "tokens": cmd_tokens, "ent": cmd_ent,
                "refs": cmd_refs, "wave": cmd_wave, "beach": cmd_beach}
    if cmd not in handlers:
        print("unknown command %r" % cmd)
        return 2
    handlers[cmd](args[0])
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
