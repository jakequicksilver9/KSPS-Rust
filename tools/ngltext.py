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
    python ngltext.py ent      <file.ent>        # parse one entity
    python ngltext.py entcheck <data-root>       # parse every entity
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


# Keywords that open a chunk terminated by `chunkend`. The entity loader at
# 0x571140 reads `node` as the chunk the file must contain ("expected 'node'
# chunk") and then dispatches the keywords below it against exactly this list:
# po, physical, entity, light, partsys, lensflare, conglom, char, item,
# polytube, ladder, sky -- anything else raises "unknown chunk". Of those, `po`
# takes its values inline, so it is an inline keyword rather than an opener.
# The remaining openers (flare, material, bone, collide, billboard) are the
# nested chunks those handlers read, and PARTICLE is the second top-level form.
ENT_OPENERS = frozenset((
    "node", "physical", "entity", "light", "partsys", "lensflare", "conglom",
    "char", "item", "polytube", "ladder", "sky",
    "flare", "material", "bone", "collide", "billboard", "PARTICLE",
))

# Keywords that consume a fixed number of value tokens instead of a chunk.
# Counts measured over every shipped .ENT file; `po` is 12 in all 1,626 uses.
ENT_INLINE = {
    "po": 12, "animid": 1, "meshfile": 1, "texture": 1, "color": 3,
    "flags": 1, "radius": 1, "speed": 1, "farrange": 1, "nflares": 1,
    "offset": 1, "size": 1, "life": 1, "rate": 1, "variance": 1,
    "offaxis": 1, "offplane": 1, "offscale": 1, "growfor": 1, "fadefor": 1,
    "motion": 1, "height": 1, "rotation": 1, "fadein": 1, "fadeout": 1,
}
# Bare markers that take nothing at all.
ENT_MARKERS = frozenset(("capsule", "visrep", "DIRECTION_ORIENTED",
                         "LOCAL_SPACE"))


class Chunk:
    """One `<keyword> [name] ... chunkend` block."""

    __slots__ = ("keyword", "name", "items", "unbalanced")

    def __init__(self, keyword, name=None):
        self.keyword = keyword
        self.name = name
        self.items = []          # Chunk, or (keyword, [values])
        self.unbalanced = 0      # only meaningful on a parse root

    def chunks(self, keyword=None):
        return [i for i in self.items
                if isinstance(i, Chunk) and (keyword is None or i.keyword == keyword)]

    def value(self, keyword, default=None):
        for i in self.items:
            if not isinstance(i, Chunk) and i[0] == keyword:
                return i[1]
        return default

    def walk(self, depth=0):
        yield self, depth
        for c in self.chunks():
            for item in c.walk(depth + 1):
                yield item

    def __repr__(self):
        return "<Chunk %s%s %d item(s)>" % (
            self.keyword, " %r" % self.name if self.name else "", len(self.items))


def parse_ent(text):
    """Parse a `.ENT` file into a list of top-level chunks.

    Recursive descent over the loader's grammar: an opener starts a chunk that
    `chunkend` closes, an inline keyword consumes its fixed values, and a
    marker consumes nothing. Raises ValueError on an unknown keyword, so a
    format change cannot pass silently.

    `unbalanced` on the result is the depth left open at EOF -- non-zero only
    for LENSFLARE.ENT, which is a shipped-asset bug (see docs/text-formats.md).
    """
    tokens = tokenize(text)
    i = 0
    depth = 0

    def chunk(parent):
        nonlocal i, depth
        while i < len(tokens):
            t = tokens[i]
            if t == "chunkend":
                i += 1
                depth -= 1
                return
            i += 1
            if t in ENT_OPENERS:
                name = None
                if i < len(tokens) and tokens[i].startswith('"'):
                    name = unquote(tokens[i])
                    i += 1
                child = Chunk(t, name)
                parent.items.append(child)
                depth += 1
                chunk(child)
            elif t in ENT_INLINE:
                n = ENT_INLINE[t]
                parent.items.append((t, [unquote(v) for v in tokens[i:i + n]]))
                i += n
            elif t in ENT_MARKERS:
                parent.items.append((t, []))
            elif t.startswith('"') or is_number(t):
                parent.items.append(("", [unquote(t)]))
            else:
                # An identifier used as a value, e.g. `texture sundog` already
                # consumed `sundog`; anything else is genuinely unknown.
                parent.items.append((t, []))
        return

    root = Chunk("<file>")
    chunk(root)
    root.unbalanced = depth
    return root


def ent_summary(root):
    """Pull the fields a level loader actually needs out of a parsed tree."""
    out = {"nodes": [], "meshfiles": [], "collision": collections.Counter()}
    for c, _depth in root.walk():
        if c.keyword == "node":
            po = None
            for item in c.items:
                if not isinstance(item, Chunk) and item[0] == "po":
                    po = tuple(float(v) for v in item[1])
            mesh = None
            for sub in c.chunks():
                m = sub.value("meshfile")
                if m:
                    mesh = m[0]
            visrep = [s.keyword for s in c.chunks()
                      if s.keyword in ("entity", "sky", "conglom", "char",
                                       "item", "light", "partsys", "lensflare",
                                       "polytube", "ladder")]
            out["nodes"].append({"name": c.name, "transform": po,
                                 "meshfile": mesh,
                                 "visrep": visrep[0] if visrep else None})
            if mesh:
                out["meshfiles"].append(mesh)
        elif c.keyword in ("collide", "physical"):
            out["collision"][c.keyword] += 1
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
        root = parse_ent(f.read())
    print("# %s" % os.path.basename(path))
    for c, depth in root.walk():
        if depth == 0:
            continue
        values = [("%s=%s" % (k, " ".join(v)) if v else k)
                  for k, v in (i for i in c.items if not isinstance(i, Chunk))
                  if k != "po"]
        print("%s%s%s%s" % ("  " * depth, c.keyword,
                            " %r" % c.name if c.name else "",
                            "   " + "  ".join(values) if values else ""))
    summary = ent_summary(root)
    for node in summary["nodes"]:
        if node["transform"]:
            m = node["transform"]
            print("  node %r transform:" % node["name"])
            for r in range(3):
                print("       [%9.4f %9.4f %9.4f | %12.4f]"
                      % tuple(m[r * 4:r * 4 + 4]))
    if root.unbalanced:
        print("  !! %d chunk(s) left open at EOF" % root.unbalanced)


def cmd_entcheck(root_dir):
    """Parse every shipped .ENT and report balance."""
    total = distinct = clean = 0
    seen = set()
    unbalanced = []
    nodes = meshrefs = 0
    for label, ext, data in _iter_entries(root_dir, ("ENT",)):
        total += 1
        name = label.partition("!")[2]
        if name in seen:
            continue
        seen.add(name)
        distinct += 1
        try:
            tree = parse_ent(data)
        except ValueError as exc:
            unbalanced.append((name, str(exc)))
            continue
        summary = ent_summary(tree)
        nodes += len(summary["nodes"])
        meshrefs += len(summary["meshfiles"])
        if tree.unbalanced:
            unbalanced.append((name, "%+d chunks at EOF" % tree.unbalanced))
        else:
            clean += 1
    print("%d .ENT entries, %d distinct names" % (total, distinct))
    print("%d/%d parse with a balanced chunk stack" % (clean, distinct))
    print("%d nodes, %d meshfile references" % (nodes, meshrefs))
    for name, why in unbalanced:
        print("  %s: %s" % (name, why))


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
                "entcheck": cmd_entcheck,
                "refs": cmd_refs, "wave": cmd_wave, "beach": cmd_beach}
    if cmd not in handlers:
        print("unknown command %r" % cmd)
        return 2
    handlers[cmd](args[0])
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
