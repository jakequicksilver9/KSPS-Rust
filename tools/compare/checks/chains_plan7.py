"""Plan 7 join check: every recorded state change agrees in the same step.

`cross_family_chains` over all recordings: every recorded state change
N -> N+1 (a pair that `stepcheck` scores: consecutive records, or a
respawn pair) in snap/*.snap, plan5_*.snap, plan6_*.snap, plan7_*.snap and
repeat_*/**.snap, scored on the next state the Rust engine's step
(`engine::step`, the step `stepcheck` scores) predicts from record N plus
the step's own inputs. Unlike chains_plan5.py / chains_plan6.py nothing is
filtered by family: after plan 7 every state the soak reaches is ported, so
the gate is every state change.

Each pair is grouped by the families of N and N+1 (engine/step.rs
FAMILIES, the groups below). The plan-7 states get their own lines:
  trick  state 1 (engine/air/flip.rs, the trick input engine/trick.rs);
  leftover  0x57, 0xf (engine/leftover.rs);
  face  0x14, 0x17..0x1b, 0x35, 0x38..0x3c, 0x42..0x44, 0x46, 0x5f
        (engine/face.rs);
each split into entry (N+1 in the group, N not), within, exit.

A pair whose N is unported cannot be stepped by a port: kind
`from-unported`, listed, not gated. Pairs from FORCED recordings (a state
written by the live tool) are counted apart and not gated.

The tables are the played row's (AIRFIX.md (e)): `handover` maps a
recording's row word to the row whose tables reproduce its recorded
surface points (crates/ksps-formats/examples/common/played_row.rs);
`--row-word` passes handover's `--row-word` (the recorded word's tables,
plan 6's rule) for comparison.

The step's ORACLE-FED reads are stepcheck's; `handover` names the ones each
pair's step took, and the report counts the gated pairs that took any.

Gate: agreement over all gated pairs >= 99.5 % (plan 7 Review Focus 5),
exit 0; else exit 1.

Usage: python chains_plan7.py [--tsv FILE] [--out FILE] [--row-word]
  --tsv  read handover's output instead of running it
  --out  detail (markdown); default .superpowers/lane/chains_plan7.md
"""
import collections
import glob
import os
import subprocess
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import dataroot  # noqa: E402

GROUPS = {
    "trick": {1},
    "leftover": {0x57, 0xF},
    "face": {0x14, 0x17, 0x18, 0x19, 0x1A, 0x1B, 0x35, 0x38, 0x39, 0x3A, 0x3B, 0x3C,
             0x42, 0x43, 0x44, 0x46, 0x5F},
    "flight": {0x25, 0x12, 0x11},
    "flip": {0x58, 0x59, 0xB, 0xC},
    "fturn": {0x29, 0x2A, 0x2B, 0x2C},
    "jturn": {0x1D, 0x3E, 0x2F, 0x23},
    "ride": {0x4A, 0x1C, 0x3D, 0x32, 0x2D, 0x33, 0x26, 0x27, 0x30, 0x31},
    "limits": {0x53, 0x54, 0x24, 0x47},
    "takeoff": {4, 5, 6, 7, 2, 0xE, 0x56},
}
PLAN7 = ("trick", "leftover", "face")
FORCED = ("plan5_extra_1", "plan6_force5e")
GATE = 99.5


def group(s):
    for g, ss in GROUPS.items():
        if s in ss:
            return g
    return "unported"


def recordings():
    c = os.path.join(dataroot.captures(), "compare")
    files = sorted(glob.glob(os.path.join(c, "snap", "*.snap")))
    for p in ("plan5_*.snap", "plan6_*.snap", "plan7_*.snap"):
        files += sorted(glob.glob(os.path.join(c, p)))
    files += sorted(glob.glob(os.path.join(c, "repeat_*", "**", "*.snap"), recursive=True))
    return files


def run_handover(row_word):
    files = recordings()
    if not files:
        dataroot.skip("no recordings under " + dataroot.captures())
        sys.exit(0)
    if not os.path.isdir(dataroot.game()):
        dataroot.skip("no game at " + dataroot.game_root())
        sys.exit(0)
    cmd = ["cargo", "run", "-q", "--release", "-p", "ksps-formats", "--example", "handover", "--"]
    cmd += files + ["--game", dataroot.game_root()] + (["--row-word"] if row_word else [])
    r = subprocess.run(cmd, cwd=dataroot.REPO, capture_output=True, text=True)
    if r.returncode != 0:
        sys.stderr.write(r.stderr[-4000:])
        sys.exit(2)
    return r.stdout.splitlines(), len(files)


def main(argv):
    tsv = None
    row_word = False
    out = os.path.join(dataroot.REPO, ".superpowers", "lane", "chains_plan7.md")
    it = iter(argv)
    for a in it:
        if a == "--tsv":
            tsv = next(it)
        elif a == "--out":
            out = next(it)
        elif a == "--row-word":
            row_word = True
        else:
            sys.exit("usage: chains_plan7.py [--tsv FILE] [--out FILE] [--row-word]")
    if tsv:
        lines = open(tsv).read().splitlines()
        nfiles = len({l.split("\t")[0] for l in lines})
    else:
        lines, nfiles = run_handover(row_word)

    by = collections.defaultdict(lambda: [0, 0, 0])   # (ga, gb, a, b) -> [n, ok, oracle]
    p7 = collections.defaultdict(lambda: [0, 0])      # (group, kind) -> [n, ok]
    orc_names = collections.Counter()
    misses = []
    forced = [0, 0]
    fu = [0, 0]
    for l in lines:
        f, fr, a, ma, b, mb, p, pe, se, rd = l.split("\t")
        a, b, p, ma, mb = int(a, 16), int(b, 16), int(p, 16), int(ma), int(mb)
        name = os.path.basename(f)
        ok = p == b
        if any(name.startswith(x) for x in FORCED):
            forced[0] += 1; forced[1] += ok
            continue
        ga, gb = group(a), group(b)
        if ga == "unported":
            fu[0] += 1; fu[1] += ok
            continue
        row = by[(ga, gb, a, b)]
        row[0] += 1; row[1] += ok; row[2] += rd != "-"
        if rd != "-":
            orc_names.update(rd.split(","))
        for g in PLAN7:
            if ga == g or gb == g:
                k = "within" if ga == gb else ("exit" if ga == g else "entry")
                p7[(g, k)][0] += 1; p7[(g, k)][1] += ok
        if not ok:
            misses.append((name, int(fr), a, ma, b, mb, p, rd))

    gn = sum(v[0] for v in by.values())
    gok = sum(v[1] for v in by.values())
    gorc = sum(v[2] for v in by.values())
    pct = 100.0 * gok / gn if gn else 0.0
    gg = collections.defaultdict(lambda: [0, 0])
    for (ga, gb, _, _), (n, ok, _) in by.items():
        gg[(ga, gb)][0] += n; gg[(ga, gb)][1] += ok

    md = ["# cross_family_chains (plan 7, every state change)", "",
          "%d recordings, %d state-change lines from handover%s." %
          (nfiles, len(lines), " (`--row-word`: the recorded word's tables)" if row_word
           else " (played row's tables, AIRFIX.md (e))"), "",
          "Gate: %d / %d = %.2f %% (needs >= %.1f %%). Pairs from FORCED recordings (%s), not "
          "gated: %d (%d agree). From an unported N (not gated): %d (%d agree)."
          % (gok, gn, pct, GATE, ", ".join(FORCED), forced[0], forced[1], fu[0], fu[1]), "",
          "ORACLE-FED reads taken by gated pairs: %d pairs; by name: %s" %
          (gorc, ", ".join("%s %d" % kv for kv in orc_names.most_common()) or "none"), "",
          "## Plan-7 states", "", "| group | kind | pairs | agree | % |", "|---|---|---|---|---|"]
    for g in PLAN7:
        for k in ("entry", "within", "exit"):
            n, ok = p7[(g, k)]
            md.append("| %s | %s | %d | %d | %s |" % (g, k, n, ok, "%.2f" % (100.0 * ok / n) if n else "-"))
    md += ["", "## Per family pair", "", "| N family | N+1 family | pairs | agree |", "|---|---|---|---|"]
    for (ga, gb), (n, ok) in sorted(gg.items(), key=lambda x: -x[1][0]):
        md.append("| %s | %s | %d | %d |" % (ga, gb, n, ok))
    md += ["", "## Per transition (misses first)", "", "| N | N+1 | pairs | agree | oracle |", "|---|---|---|---|---|"]
    for (ga, gb, a, b), (n, ok, orc) in sorted(by.items(), key=lambda x: (x[1][1] == x[1][0], -x[1][0])):
        md.append("| %#x (%s) | %#x (%s) | %d | %d | %d |" % (a, ga, b, gb, n, ok, orc))
    md += ["", "## Gated misses (first 200)", ""]
    for m in misses[:200]:
        md.append("- %s frame %d: %#x (mode %d) -> %#x (mode %d), predicted %#x; oracle %s" % m)
    if not misses:
        md.append("none")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    open(out, "w").write("\n".join(md) + "\n")

    for g in PLAN7:
        print("%-9s " % g + ", ".join("%s %d/%d" % (k, p7[(g, k)][1], p7[(g, k)][0])
                                      for k in ("entry", "within", "exit")))
    print("from-unported (not gated): %d pairs, %d agree; FORCED (not gated): %d pairs, %d agree"
          % (fu[0], fu[1], forced[0], forced[1]))
    print("gated pairs with an ORACLE-FED read: %d" % gorc)
    print("cross_family_chains: %d / %d = %.2f %% -> %s (detail %s)"
          % (gok, gn, pct, "PASS" if gn and pct >= GATE else "FAIL", out))
    return 0 if gn and pct >= GATE else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
