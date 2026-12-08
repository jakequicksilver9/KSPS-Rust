#!/usr/bin/env python3
"""Fold tools/compare/field_map.d/*.json fragments into both field_map.json copies.

    python3 tools/compare/fm_merge.py [--check]

A fragment is a JSON list of field_map entries. Entries are keyed by (region, offset).
An entry replaces the existing one at its key when that one is `unk_*` or has the same
name; a different real name is a Conflict (nothing is written). New keys are appended.
Names stay unique across all offsets (the engine looks fields up by name): reusing a name
at another offset is a Conflict. To rename a field a fragment introduced earlier (already
merged into field_map.json), give the entry `"renames": "<its current name>"`; the key is
dropped from the output.
Output format matches the original file byte for byte (indent 1, CRLF, no final newline).
"""
import glob
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
TOOLS_COPY = os.path.join(HERE, "field_map.json")
ENGINE_COPY = os.path.join(HERE, "..", "..", "crates", "ksps-formats", "src", "engine", "field_map.json")
FRAG_DIR = os.path.join(HERE, "field_map.d")


class Conflict(Exception):
    pass


def dump(entries):
    return json.dumps(entries, indent=1, ensure_ascii=False).replace("\n", "\r\n").encode("utf-8")


def _key(e):
    return (e["region"], e["offset"])


def merge(base, fragments):
    """fragments: list of (label, entries). Returns the merged list; base is not modified."""
    out = [dict(e) for e in base]
    index = {_key(e): i for i, e in enumerate(out)}
    for label, entries in fragments:
        for e in entries:
            k = _key(e)
            i = index.get(k)
            if i is None:
                index[k] = len(out)
                out.append(dict(e))
                continue
            old = out[i]["name"]
            if old != e["name"] and not old.startswith("unk_") and e.get("renames") != old:
                raise Conflict(f"{label}: {k[0]}+{k[1]:#x} is named {old!r}, fragment says {e['name']!r}")
            out[i] = {n: v for n, v in e.items() if n != "renames"}
    # Rust looks fields up by name (state.rs): a real name must stay unique.
    seen = {}
    for e in out:
        n = e["name"]
        if n.startswith("unk_"):
            continue
        if n in seen and seen[n] != _key(e):
            a, b = seen[n], _key(e)
            raise Conflict(f"name {n!r} is used at {a[0]}+{a[1]:#x} and {b[0]}+{b[1]:#x}")
        seen[n] = _key(e)
    return out


def load_fragments(frag_dir):
    res = []
    for p in sorted(glob.glob(os.path.join(frag_dir, "*.json"))):
        with open(p, "rb") as f:
            res.append((os.path.basename(p), json.loads(f.read())))
    return res


def run(copies, frag_dir, check=False):
    """Merge into every copy; returns True if any copy changed. check: write nothing."""
    raws = []
    for p in copies:
        with open(p, "rb") as f:
            raws.append(f.read())
    if any(r != raws[0] for r in raws):
        raise Conflict("field_map.json copies differ before merging: " + ", ".join(copies))
    merged = dump(merge(json.loads(raws[0]), load_fragments(frag_dir)))
    changed = merged != raws[0]
    if changed and not check:
        for p in copies:
            with open(p, "wb") as f:
                f.write(merged)
    return changed


def main(argv):
    # Anything but --check (--help included) is refused before any merge runs:
    # an unknown argument used to fall through to a real merge.
    unknown = [a for a in argv if a != "--check"]
    if unknown:
        print("usage: fm_merge.py [--check]  (unknown argument: %s)" % " ".join(unknown), file=sys.stderr)
        return 2
    check = "--check" in argv
    try:
        changed = run([TOOLS_COPY, ENGINE_COPY], FRAG_DIR, check=check)
    except Conflict as e:
        print("CONFLICT:", e, file=sys.stderr)
        return 1
    print(("would change" if check else "updated") if changed else "up to date")
    return 1 if (check and changed) else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
