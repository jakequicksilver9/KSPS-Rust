"""Plan 5 join check: cross-family hand-overs agree in the same step.

`cross_family_chains`: every recorded state change N -> N+1 that crosses a
family boundary and touches one of plan 5's states, scored on the next state
the Rust engine's step (`engine::step`, the same step `stepcheck` scores)
predicts from record N plus the step's own inputs.

Plan 5's states, in four groups (one per port):
  fturn   0x29 0x2a 0x2b 0x2c      (engine/fturn.rs)
  jturn   0x1d 0x3e 0x2f 0x23      (engine/jturn.rs, mode 5's handler)
  duck    0x07                     (engine/takeoff.rs, plan 5 D2)
  late    0x56                     (engine/takeoff.rs, plan 5 D2)
The families before plan 5: ride (engine/ride.rs STATES), limits
(engine/limits.rs STATES), takeoff (engine/takeoff.rs STATES less 0x07 and
0x56); any other state is "unported".

A pair is in scope when its two states are in different groups and at least
one is a plan-5 state:
  exit   N in plan 5, N+1 in another plan-5 group or in ride/limits/takeoff
         (the brief's set: "between two of this plan's families, or into
         ride/limits/takeoff");
  entry  N in ride/limits/takeoff, N+1 in plan 5 (the hand-over the other
         way; scored too, reported apart);
  mode6  N in jturn, N+1 0x25 or 0x12: the hand-over to mode 6's handler
         (not ported). Expected misses: counted and listed, excluded from the
         gate whatever their outcome;
  unported  any other plan-5 exit into an unported state; listed, not gated.
Gate: exit + entry agreement >= 99 %, exit 0; else exit 1.

The step's ORACLE-FED reads are stepcheck's (record N+1: the query outputs
where the record has no wave2, clip_finished without a timers region, ...);
the `handover` example names the ones each pair's step took, and the report
counts the in-scope pairs that took any. Records the live tool wrote (a
forced entry: plan5_extra_1's 0x56) are not consecutive pairs and are never
scored; pairs from plan5_extra_1 are labelled FORCED anyway.

Pairs come from crates/ksps-formats/examples/handover.rs (owned with this
check), run over snap/*.snap, plan5_*.snap and repeat_*/**.snap.

Usage: python chains_plan5.py [--tsv FILE] [--out FILE]
  --tsv  read handover's output instead of running it
  --out  detail (markdown); default .superpowers/lane/chains_plan5.md
"""
import collections
import glob
import os
import subprocess
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import dataroot  # noqa: E402

GROUPS = {
    "fturn": {0x29, 0x2A, 0x2B, 0x2C},
    "jturn": {0x1D, 0x3E, 0x2F, 0x23},
    "duck": {0x07},
    "late": {0x56},
}
OLD = {
    "ride": {0x4A, 0x1C, 0x3D, 0x32, 0x2D, 0x33, 0x26, 0x27, 0x30, 0x31},
    "limits": {0x53, 0x54, 0x24, 0x47},
    "takeoff": {4, 5, 6, 2, 0xE},
}
MODE6 = {0x25, 0x12}
FORCED = ("plan5_extra_1",)


def group(s):
    for g, ss in list(GROUPS.items()) + list(OLD.items()):
        if s in ss:
            return g
    return "unported"


def kind(a, b):
    ga, gb = group(a), group(b)
    if ga == gb:
        return None
    if ga in GROUPS:
        if ga == "jturn" and b in MODE6:
            return "mode6"
        if gb in GROUPS or gb in OLD:
            return "exit"
        return "unported"
    if gb in GROUPS and ga in OLD:
        return "entry"
    return None


def recordings():
    c = os.path.join(dataroot.captures(), "compare")
    files = sorted(glob.glob(os.path.join(c, "snap", "*.snap")))
    files += sorted(glob.glob(os.path.join(c, "plan5_*.snap")))
    files += sorted(glob.glob(os.path.join(c, "repeat_*", "**", "*.snap"), recursive=True))
    return files


def run_handover():
    files = recordings()
    if not files:
        dataroot.skip("no recordings under " + dataroot.captures())
        sys.exit(0)
    if not os.path.isdir(dataroot.game()):
        dataroot.skip("no game at " + dataroot.game_root())
        sys.exit(0)
    cmd = ["cargo", "run", "-q", "--release", "-p", "ksps-formats", "--example", "handover", "--"]
    cmd += files + ["--game", dataroot.game_root()]
    r = subprocess.run(cmd, cwd=dataroot.REPO, capture_output=True, text=True)
    if r.returncode != 0:
        sys.stderr.write(r.stderr[-4000:])
        sys.exit(2)
    return r.stdout.splitlines(), len(files)


def main(argv):
    tsv = None
    out = os.path.join(dataroot.REPO, ".superpowers", "lane", "chains_plan5.md")
    it = iter(argv)
    for a in it:
        if a == "--tsv":
            tsv = next(it)
        elif a == "--out":
            out = next(it)
        else:
            sys.exit("usage: chains_plan5.py [--tsv FILE] [--out FILE]")
    if tsv:
        lines = open(tsv).read().splitlines(); nfiles = len({l.split("\t")[0] for l in lines})
    else:
        lines, nfiles = run_handover()

    by = collections.defaultdict(lambda: [0, 0, 0])   # (kind, a, b) -> [n, ok, oracle]
    misses = []
    forced = 0
    for l in lines:
        f, fr, a, ma, b, mb, p, pe, se, rd = l.split("\t")
        a, b, p = int(a, 16), int(b, 16), int(p, 16)
        k = kind(a, b)
        if k is None:
            continue
        name = os.path.basename(f)
        if any(name.startswith(x) for x in FORCED):
            forced += 1
        row = by[(k, a, b)]
        row[0] += 1; row[1] += p == b; row[2] += rd != "-"
        if p != b:
            misses.append((k, name, int(fr), a, int(ma), b, int(mb), p, rd))

    tot = collections.defaultdict(lambda: [0, 0, 0])
    for (k, a, b), (n, ok, orc) in by.items():
        t = tot[k]; t[0] += n; t[1] += ok; t[2] += orc
    gn = tot["exit"][0] + tot["entry"][0]
    gok = tot["exit"][1] + tot["entry"][1]
    pct = 100.0 * gok / gn if gn else 0.0

    md = ["# cross_family_chains (plan 5)", "",
          "%d recordings, %d state-change lines from handover." % (nfiles, len(lines)), "",
          "| kind | pairs | next state agrees | % | pairs whose step took an ORACLE-FED read |",
          "|---|---|---|---|---|"]
    for k in ("exit", "entry", "mode6", "unported"):
        n, ok, orc = tot[k]
        md.append("| %s | %d | %d | %s | %d |" % (k, n, ok, "%.2f" % (100.0 * ok / n) if n else "-", orc))
    md += ["", "Gate (exit + entry): %d / %d = %.2f %% (needs >= 99 %%). Pairs from FORCED recordings "
           "(%s): %d." % (gok, gn, pct, ", ".join(FORCED), forced), "",
           "## Per transition", "", "| kind | N | N+1 | pairs | agree | oracle |", "|---|---|---|---|---|---|"]
    for (k, a, b), (n, ok, orc) in sorted(by.items(), key=lambda x: (x[0][0], x[0][1], x[0][2])):
        md.append("| %s | %#x (%s) | %#x (%s) | %d | %d | %d |" % (k, a, group(a), b, group(b), n, ok, orc))
    md += ["", "## Misses (first 60)", ""]
    for m in misses[:60]:
        md.append("- %s %s frame %d: %#x (mode %d) -> %#x (mode %d), predicted %#x; oracle %s" % m)
    if not misses:
        md.append("none")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    open(out, "w").write("\n".join(md) + "\n")

    for k in ("exit", "entry", "mode6", "unported"):
        n, ok, orc = tot[k]
        print("%-8s %5d pairs, %5d agree%s" % (k, n, ok, " (%.2f %%)" % (100.0 * ok / n) if n else ""))
    print("mode-6 hand-overs (expected misses, not gated): %d, of which the engine named the state: %d"
          % (tot["mode6"][0], tot["mode6"][1]))
    print("cross_family_chains: %d / %d = %.2f %% -> %s (detail %s)"
          % (gok, gn, pct, "PASS" if gn and pct >= 99.0 else "FAIL", out))
    return 0 if gn and pct >= 99.0 else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
