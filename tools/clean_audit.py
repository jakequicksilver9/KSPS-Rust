#!/usr/bin/env python3
"""Clean-copy audit: count what would contaminate a clean copy of the engine.

Spec: docs/superpowers/specs/2026-12-08-engine-separation-design.md
("Clean-copy checklist and audit"). Python 3 standard library only.

Usage (from anywhere; the tree defaults to this repository):

    python tools/clean_audit.py --report            # table per directory group
    python tools/clean_audit.py --report --by-file  # one row per file with hits
    python tools/clean_audit.py --check             # exit 1 if engine/ or look/ grew
    python tools/clean_audit.py --update-baseline   # rewrite the baseline file
    python tools/clean_audit.py --report PATH       # audit another tree (the copy)

Options: --baseline FILE (default tools/clean_audit_baseline.json),
--only CAT[,CAT] (restrict --check to some categories), --walk (list files by
directory walk even inside a git checkout).

What is counted (occurrences, not lines), see CATEGORIES below:

    address       0x4xxxxx..0x9xxxxx, six hex digits: the executable's range
    fun_dat       FUN_/DAT_/LAB_/PTR_ names from the disassembly
    re_tag        FITTED / ORACLE-FED labels
    beach_name    original beach and level names
    format_name   format-reader modules (st2::, beachdata:: ...) and extensions
    asset_name    original file names (SYSTEM.ST2 ...) and identifiers (PELVIS ...)
    trademark     the original game's and publishers' names
    project_name  "ksps" outside the executable's file name
    include       include_str! / include_bytes!
    exe_name      ksps.exe / kspsOLD.exe
    io_read       file-system reads and stash parsing (fs::read, File::open ...)

Groups: a file belongs to the nearest enclosing `engine` (or `*-engine`) or
`look` directory if it has one, else to its crate (`crates/<name>`), else to
its top-level directory. Counts are kept apart for code and for tests: a
`tests` directory, a `tests.rs` file, or everything from an inline
`#[cfg(test)] mod x {` to the end of the file.

--check enforces "no new original names in engine/ or look/": for each kind
(all engine groups summed, all look groups summed), scope and category, the
count must not exceed the baseline. Counts may fall freely; run
--update-baseline after they do (or after a deliberate, reviewed increase) so
the lower number becomes the new ceiling. Other groups are reported only.

Files are listed with `git ls-files` when the tree is a git checkout, so
untracked data and build output never count. Only text source files are read
(see EXTENSIONS). To prove a copy clean, run --report on it and look for an
all-zero table.

Tests: python -m unittest discover -s tools/tests
"""
import argparse
import json
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
DEFAULT_ROOT = os.path.dirname(HERE)
DEFAULT_BASELINE = os.path.join(HERE, "clean_audit_baseline.json")

EXTENSIONS = {".rs", ".toml", ".json", ".md", ".py", ".sh", ".txt", ".wgsl",
              ".glsl", ".ron", ".yml", ".yaml", ".html"}
SKIP_DIRS = {"target", "captures", "node_modules", "__pycache__"}

# Upper case only: these are also ordinary words.
_BEACH_UPPER = ("ANTARCTI|ANTARCTICA|BELLS|BELLSNIG|BELLSNIGHT|CORTESBA|"
                "CORTESBANK|COSMOS|CURRENSP|CURRENSPOINT|GLAND|GLAND2|INDOOR|"
                "JAWS|JAWSBIG|JEFFERSO|JEFFERSONBAY|KIRRA|KIRRA2|MAVBIG|"
                "MAVERICK|MAVERICKS|MUNDAKA|MUNDAKA2|NOWHERE|OPENSEA|PIPELINE|"
                "SEBASTIA|SEBASTIAN|TEAEVE|TEAHUPOO|TEANIGHT|TRESTLES")
# Any case: distinctive enough not to collide with code vocabulary.
_BEACH_ANYCASE = ("teahupoo|teaeve|teanight|mundaka|trestles|mavericks?|"
                  "mavbig|kirra|jawsbig|bellsnig(?:ht)?|bells beach|"
                  "cortes ?bank?|currens ?p(?:oint)?|jefferson ?bay|"
                  "sebastian|g-land")
_FORMAT_MODULES = ("st2|anmx|xbmesh|beachdata|wavedata|breakfile|wavemode|"
                   "snapshot|replay|surferdata|trickdata|ksps_formats")
_FORMAT_EXT = ("ST2|XBMESH|ANMX|RPL|BEACH|WAVE|BREAK|ENT|SCN|TER|IFL|DAT|DDS|"
               "FON|ENX")
_ASSET_IDS = ("PELVIS|SKYCLOUDS|ANIMCLOUDS|STARFIELD|CUBEENV|KELLYSLATER|"
              "ALL_IDLE_LAYING|TRICK_[A-Z0-9_]+|PAD_[A-Z0-9_]+")
# Extend with surfer and brand names when the copy is taken (spec, step 5).
_TRADEMARKS = ("kelly\\s*slater|pro\\s+surfer|activision|aspyr|treyarch|"
               "beenox")

CATEGORIES = [
    ("address", re.compile(r"\b0x(?:00)?[4-9][0-9a-fA-F]{5}\b")),
    ("fun_dat", re.compile(
        r"\b_?(?:thunk_FUN|PTR_DAT|PTR_FUN|PTR_LAB|FUN|DAT|LAB)_[0-9a-fA-F]{6,8}\b")),
    ("re_tag", re.compile(r"\b(?:FITTED|ORACLE-FED)\b")),
    ("beach_name", re.compile(
        r"\b(?:%s)\b|(?i:\b(?:%s)\b)" % (_BEACH_UPPER, _BEACH_ANYCASE))),
    ("format_name", re.compile(
        r"\b(?:%s)::|\bcrate::wave\b|(?<![A-Za-z0-9_])\.(?:%s)\b|(?<![A-Za-z0-9_.])(?:ANMX|XBMESH|ST2)\b"
        % (_FORMAT_MODULES, _FORMAT_EXT))),
    ("asset_name", re.compile(
        r"(?<![A-Za-z0-9_])[A-Z0-9_]+\.(?:%s)\b|\b(?:%s)\b" % (_FORMAT_EXT, _ASSET_IDS))),
    ("trademark", re.compile(r"(?i:%s)" % _TRADEMARKS)),
    ("project_name", re.compile(r"(?i:ksps(?!(?:old)?\.exe))")),
    ("include", re.compile(r"\binclude_(?:str|bytes)!")),
    ("exe_name", re.compile(r"(?i:\bksps(?:old)?\.exe\b)")),
    ("io_read", re.compile(
        r"\b(?:fs::read\w*|File::open|OpenOptions|read_dir|read_to_string|"
        r"read_to_end|Stash::parse)\b")),
]
NAMES = [name for name, _ in CATEGORIES]
SCOPES = ("code", "test")
CHECKED_KINDS = ("engine", "look")

_CFG_TEST = re.compile(r"^\s*#\[cfg\(test\)\]\s*$")
_ATTR = re.compile(r"^\s*(?:#\[.*\]\s*)?$")
_INLINE_MOD = re.compile(r"^\s*(?:pub(?:\([a-z]+\))?\s+)?mod\s+\w+\s*\{")


def classify(rel):
    """(group, kind) for a path relative to the tree root, '/' separated."""
    parts = rel.split("/")
    dirs = parts[:-1]
    for i in range(len(dirs) - 1, -1, -1):
        d = dirs[i]
        if d == "engine" or d.endswith("-engine"):
            return "/".join(dirs[:i + 1]), "engine"
        if d == "look":
            return "/".join(dirs[:i + 1]), "look"
    if len(dirs) >= 2 and dirs[0] == "crates":
        return "/".join(dirs[:2]), "other"
    return (dirs[0] if dirs else "."), "other"


def is_test_path(rel):
    parts = rel.split("/")
    name = parts[-1]
    return ("tests" in parts[:-1] or name == "tests.rs"
            or name.startswith("test_") or name.endswith("_test.rs"))


def test_start(lines):
    """Index of the first line of an inline `#[cfg(test)] mod x {`, or None."""
    for i, line in enumerate(lines):
        if not _CFG_TEST.match(line):
            continue
        j = i + 1
        while j < len(lines) and _ATTR.match(lines[j]):
            j += 1
        if j < len(lines) and _INLINE_MOD.match(lines[j]):
            return i
    return None


def zero():
    return {name: 0 for name in NAMES}


def count_text(text):
    return {name: len(rx.findall(text)) for name, rx in CATEGORIES}


def scan_text(rel, text):
    """{'code': {cat: n}, 'test': {cat: n}} for one file's contents."""
    if is_test_path(rel):
        return {"code": zero(), "test": count_text(text)}
    if rel.endswith(".rs"):
        lines = text.split("\n")
        cut = test_start(lines)
        if cut is not None:
            return {"code": count_text("\n".join(lines[:cut])),
                    "test": count_text("\n".join(lines[cut:]))}
    return {"code": count_text(text), "test": zero()}


def list_files(root, walk=False):
    """Sorted relative paths ('/' separated) of the files to read."""
    rels = None
    if not walk:
        try:
            out = subprocess.run(
                ["git", "-C", root, "ls-files", "-z"], capture_output=True)
            if out.returncode == 0:
                rels = [p for p in out.stdout.decode("utf-8", "replace").split("\0") if p]
        except OSError:
            pass
    if rels is None:
        rels = []
        for base, dirs, files in os.walk(root):
            dirs[:] = sorted(d for d in dirs
                             if d not in SKIP_DIRS and not d.startswith("."))
            for f in files:
                rels.append(os.path.relpath(os.path.join(base, f), root)
                            .replace(os.sep, "/"))
    return sorted(r for r in rels
                  if os.path.splitext(r)[1].lower() in EXTENSIONS)


def scan_tree(root, walk=False, kinds=None):
    """{rel: {'code': {...}, 'test': {...}}} for every file with a hit.

    `kinds` limits the scan to groups of those kinds (--check reads only the
    engine and look directories, which keeps it quick)."""
    out = {}
    for rel in list_files(root, walk):
        if kinds and classify(rel)[1] not in kinds:
            continue
        try:
            with open(os.path.join(root, rel), encoding="utf-8",
                      errors="replace") as fh:
                text = fh.read()
        except OSError:
            continue
        counts = scan_text(rel, text)
        if any(counts[s][n] for s in SCOPES for n in NAMES):
            out[rel] = counts
    return out


def by_group(files):
    """{group: {'kind': k, 'code': {...}, 'test': {...}}}."""
    groups = {}
    for rel, counts in files.items():
        group, kind = classify(rel)
        g = groups.setdefault(
            group, {"kind": kind, "code": zero(), "test": zero()})
        for s in SCOPES:
            for n in NAMES:
                g[s][n] += counts[s][n]
    return dict(sorted(groups.items()))


def kind_totals(groups):
    """{kind: {scope: {cat: n}}} summed over the checked kinds."""
    totals = {k: {s: zero() for s in SCOPES} for k in CHECKED_KINDS}
    for g in groups.values():
        if g.get("kind") in totals:
            for s in SCOPES:
                for n in NAMES:
                    totals[g["kind"]][s][n] += g.get(s, {}).get(n, 0)
    return totals


def compare(groups, baseline_groups, only=None):
    """List of (kind, scope, category, baseline, now) where now > baseline."""
    now = kind_totals(groups)
    base = kind_totals(baseline_groups)
    grown = []
    for k in CHECKED_KINDS:
        for s in SCOPES:
            for n in NAMES:
                if only and n not in only:
                    continue
                if now[k][s][n] > base[k][s][n]:
                    grown.append((k, s, n, base[k][s][n], now[k][s][n]))
    return grown


def table(rows):
    """rows: list of (label, counts). Returns the formatted lines."""
    rows = [(label, c) for label, c in rows if any(c[n] for n in NAMES)]
    width = max([len(label) for label, _ in rows] + [5])
    cols = [max(len(n), 6) for n in NAMES]
    lines = [" ".join(["group".ljust(width)]
                      + [n.rjust(w) for n, w in zip(NAMES, cols)])]
    for label, c in rows:
        lines.append(" ".join([label.ljust(width)]
                              + [str(c[n]).rjust(w) for n, w in zip(NAMES, cols)]))
    return lines


def report(files, per_file=False):
    rows = []
    if per_file:
        for rel, c in files.items():
            rows.append((rel, c["code"]))
            rows.append((rel + " [test]", c["test"]))
    else:
        for group, g in by_group(files).items():
            mark = " *" if g["kind"] in CHECKED_KINDS else ""
            rows.append((group + mark, g["code"]))
            rows.append((group + " [test]" + mark, g["test"]))
    lines = table(rows)
    if not per_file:
        lines.append("* checked against the baseline by --check")
    return lines


def load_baseline(path):
    with open(path, encoding="utf-8") as fh:
        return json.load(fh)["groups"]


def write_baseline(path, groups):
    doc = {"version": 1,
           "note": "Written by tools/clean_audit.py --update-baseline. "
                   "--check compares the engine and look totals against it.",
           "groups": groups}
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        json.dump(doc, fh, indent=1, sort_keys=True)
        fh.write("\n")


def main(argv=None):
    ap = argparse.ArgumentParser(
        description="Count original-game references in a tree.",
        epilog="See the top of this file for the categories and the rule.")
    mode = ap.add_mutually_exclusive_group(required=True)
    mode.add_argument("--report", action="store_true")
    mode.add_argument("--check", action="store_true")
    mode.add_argument("--update-baseline", action="store_true")
    ap.add_argument("root", nargs="?", default=DEFAULT_ROOT)
    ap.add_argument("--baseline", default=DEFAULT_BASELINE)
    ap.add_argument("--by-file", action="store_true")
    ap.add_argument("--only", default="")
    ap.add_argument("--walk", action="store_true")
    args = ap.parse_args(argv)

    only = {c for c in args.only.split(",") if c}
    unknown = only - set(NAMES)
    if unknown:
        ap.error("unknown category: " + ", ".join(sorted(unknown)))

    files = scan_tree(args.root, args.walk,
                      CHECKED_KINDS if args.check else None)
    groups = by_group(files)

    if args.report:
        print("\n".join(report(files, args.by_file)))
        return 0
    if args.update_baseline:
        write_baseline(args.baseline, groups)
        print("baseline written: %s (%d groups)" % (args.baseline, len(groups)))
        return 0
    try:
        base = load_baseline(args.baseline)
    except (OSError, ValueError, KeyError) as e:
        print("clean_audit: cannot read baseline %s: %s" % (args.baseline, e),
              file=sys.stderr)
        return 2
    grown = compare(groups, base, only)
    if grown:
        print("clean_audit: counts grew beyond the baseline:")
        for k, s, n, b, v in grown:
            print("  %-6s %-4s %-12s %d -> %d (+%d)" % (k, s, n, b, v, v - b))
        print("Remove the new references, or see --report --by-file.")
        return 1
    print("clean_audit: ok (engine and look at or below the baseline)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
