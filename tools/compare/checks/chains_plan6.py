"""Plan 6 join check: every recorded hand-over into, within or out of mode 6
agrees in the same step.

`cross_family_chains`: every recorded state change N -> N+1 (a pair that
`stepcheck` scores) in which record N or record N+1 is in mode 6 (the
`mode` field), or either state is one of the air family's
(`engine/air.rs` STATES), scored on the next state the Rust engine's step
(`engine::step`, the step `stepcheck` scores) predicts from record N plus
the step's own inputs.

Kinds:
  entry   N not in mode 6, N+1 in mode 6 (mode 5's J release, the lip,
          take-off hand-overs into 0x25 / 0x12 / 0x11, ...);
  within  N and N+1 both in mode 6 (0x25 -> 0x58, 0x12 -> 1 / 2, 0x58 ->
          0xb / 0xc, ...): the A/B arm boundary is crossed here;
  exit    N in mode 6, N+1 not (the landings into ride / limits / takeoff,
          the wipe-outs).
Each kind is split by whether N+1's state is ported (engine/step.rs
FAMILIES); a pair into an unported state is still gated (the engine must
name it), and listed apart. A pair whose N is unported (0x57's re-launch
into 0x12, mode 2) cannot be stepped by a port: kind `from-unported`,
listed, not gated.

Each miss is tagged with the unported piece it needs, where one is known
(FLIP.md 10, 11): `landing-test` (N+1 0x54 from an air state: LANDING.md,
task B4; ride.rs stubs a clean landing), `trick-input` (into or out of
state 1: the trick inputs FUN_004f1c30 that set 0x1827, and state 1's clip
logic). The gate counts them; the report gives the share without them too.

Lane groups, for the per-transition table: flight 0x25 0x12 0x11
(engine/air/flight.rs), flip 0x58 0x59 0xb 0xc 1 (engine/air/flip.rs); the
older families as in chains_plan5.py.

Records the live tool wrote are not consecutive pairs and are never scored;
pairs from FORCED recordings (a state written by the tool) are counted
apart and excluded from the gate.

The step's ORACLE-FED reads are stepcheck's; `handover` names the ones each
pair's step took, and the report counts the in-scope pairs that took any.

Pairs come from crates/ksps-formats/examples/handover.rs run over
snap/*.snap, plan5_*.snap, plan6_*.snap and repeat_*/**.snap.

Gate: agreement over entry + within + exit (FORCED excluded) >= 99 %,
exit 0; else exit 1.

Usage: python chains_plan6.py [--tsv FILE] [--out FILE]
  --tsv  read handover's output instead of running it
  --out  detail (markdown); default .superpowers/lane/chains_plan6.md
"""
import collections
import glob
import os
import subprocess
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import dataroot  # noqa: E402

GROUPS = {
    "flight": {0x25, 0x12, 0x11},
    "flip": {0x58, 0x59, 0xB, 0xC, 1},
    "fturn": {0x29, 0x2A, 0x2B, 0x2C},
    "jturn": {0x1D, 0x3E, 0x2F, 0x23},
    "ride": {0x4A, 0x1C, 0x3D, 0x32, 0x2D, 0x33, 0x26, 0x27, 0x30, 0x31},
    "limits": {0x53, 0x54, 0x24, 0x47},
    "takeoff": {4, 5, 6, 7, 2, 0xE, 0x56},
}
AIR = GROUPS["flight"] | GROUPS["flip"]
FORCED = ("plan5_extra_1", "plan6_force5e")
KINDS = ("entry", "within", "exit")


def pending(a, b):
    if b == 0x54:
        return "landing-test"
    if a == 1 or b == 1:
        return "trick-input"
    return "-"


def group(s):
    for g, ss in GROUPS.items():
        if s in ss:
            return g
    return "unported"


def kind(a, ma, b, mb):
    if ma == 6 and mb == 6:
        return "within"
    if ma == 6:
        return "exit"
    if mb == 6:
        return "entry"
    if a in AIR or b in AIR:
        # an air state outside mode 6 (should not happen); scored as its
        # direction says
        return "exit" if a in AIR else "entry"
    return None


def recordings():
    c = os.path.join(dataroot.captures(), "compare")
    files = sorted(glob.glob(os.path.join(c, "snap", "*.snap")))
    files += sorted(glob.glob(os.path.join(c, "plan5_*.snap")))
    files += sorted(glob.glob(os.path.join(c, "plan6_*.snap")))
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
    out = os.path.join(dataroot.REPO, ".superpowers", "lane", "chains_plan6.md")
    it = iter(argv)
    for a in it:
        if a == "--tsv":
            tsv = next(it)
        elif a == "--out":
            out = next(it)
        else:
            sys.exit("usage: chains_plan6.py [--tsv FILE] [--out FILE]")
    if tsv:
        lines = open(tsv).read().splitlines()
        nfiles = len({l.split("\t")[0] for l in lines})
    else:
        lines, nfiles = run_handover()

    by = collections.defaultdict(lambda: [0, 0, 0])   # (kind, a, b) -> [n, ok, oracle]
    orc_names = collections.Counter()
    misses = []
    forced = [0, 0]
    for l in lines:
        f, fr, a, ma, b, mb, p, pe, se, rd = l.split("\t")
        a, b, p, ma, mb = int(a, 16), int(b, 16), int(p, 16), int(ma), int(mb)
        k = kind(a, ma, b, mb)
        if k is None:
            continue
        name = os.path.basename(f)
        if any(name.startswith(x) for x in FORCED):
            forced[0] += 1; forced[1] += p == b
            continue
        if group(a) == "unported":
            k = "from-unported"
        elif group(b) == "unported":
            k += "/unported"
        row = by[(k, a, b)]
        row[0] += 1; row[1] += p == b; row[2] += rd != "-"
        if rd != "-":
            orc_names.update(rd.split(","))
        if p != b:
            misses.append((k, name, int(fr), a, ma, b, mb, p, rd, pending(a, b)))

    tot = collections.defaultdict(lambda: [0, 0, 0])
    for (k, a, b), (n, ok, orc) in by.items():
        if k == "from-unported":
            continue
        t = tot[k]; t[0] += n; t[1] += ok; t[2] += orc
    gn = sum(t[0] for t in tot.values())
    gok = sum(t[1] for t in tot.values())
    gorc = sum(t[2] for t in tot.values())
    pct = 100.0 * gok / gn if gn else 0.0
    order = [k + s for k in KINDS for s in ("", "/unported")]
    fu = [sum(v[i] for (k, _, _), v in by.items() if k == "from-unported") for i in (0, 1)]
    why = collections.Counter(m[-1] for m in misses if m[0] != "from-unported")
    known = sum(n for w, n in why.items() if w != "-")
    pct_k = 100.0 * gok / (gn - known) if gn - known else 0.0

    md = ["# cross_family_chains (plan 6, mode 6)", "",
          "%d recordings, %d state-change lines from handover." % (nfiles, len(lines)), "",
          "| kind | pairs | next state agrees | % | pairs whose step took an ORACLE-FED read |",
          "|---|---|---|---|---|"]
    for k in order:
        n, ok, orc = tot[k]
        md.append("| %s | %d | %d | %s | %d |" % (k, n, ok, "%.2f" % (100.0 * ok / n) if n else "-", orc))
    md += ["", "Gate (all kinds): %d / %d = %.2f %% (needs >= 99 %%). Pairs from FORCED recordings "
           "(%s), not gated: %d (%d agree)." % (gok, gn, pct, ", ".join(FORCED), forced[0], forced[1]),
           "", "From an unported N (not gated): %d pairs, %d agree." % tuple(fu),
           "", "Gated misses by the unported piece they need: %s. Without those: %d / %d = %.2f %%."
           % (", ".join("%s %d" % kv for kv in why.most_common()) or "none", gok, gn - known, pct_k),
           "", "ORACLE-FED reads taken by gated pairs: %d pairs; by name: %s" %
           (gorc, ", ".join("%s %d" % kv for kv in orc_names.most_common()) or "none"), "",
           "## Per transition", "", "| kind | N | N+1 | pairs | agree | oracle |", "|---|---|---|---|---|---|"]
    order_all = order + ["from-unported"]
    for (k, a, b), (n, ok, orc) in sorted(by.items(), key=lambda x: (order_all.index(x[0][0]), x[0][1], x[0][2])):
        md.append("| %s | %#x (%s) | %#x (%s) | %d | %d | %d |" % (k, a, group(a), b, group(b), n, ok, orc))
    md += ["", "## Gated misses (first 100)", ""]
    for m in [m for m in misses if m[0] != "from-unported"][:100]:
        md.append("- %s %s frame %d: %#x (mode %d) -> %#x (mode %d), predicted %#x; oracle %s; needs %s" % m)
    if not misses:
        md.append("none")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    open(out, "w").write("\n".join(md) + "\n")

    for k in order:
        n, ok, orc = tot[k]
        print("%-16s %5d pairs, %5d agree%s" % (k, n, ok, " (%.2f %%)" % (100.0 * ok / n) if n else ""))
    print("from-unported (not gated): %d pairs, %d agree" % tuple(fu))
    print("gated misses by the piece they need: %s; without those %.2f %%"
          % (", ".join("%s %d" % kv for kv in why.most_common()) or "none", pct_k))
    print("FORCED (not gated): %d pairs, %d agree; gated pairs with an ORACLE-FED read: %d"
          % (forced[0], forced[1], gorc))
    print("cross_family_chains: %d / %d = %.2f %% -> %s (detail %s)"
          % (gok, gn, pct, "PASS" if gn and pct >= 99.0 else "FAIL", out))
    return 0 if gn and pct >= 99.0 else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
