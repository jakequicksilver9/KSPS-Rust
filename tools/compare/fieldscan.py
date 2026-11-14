#!/usr/bin/env python3
"""Scan snapshot words: which change, what they look like, what they follow.

    python3 fieldscan.py RUN.snap [RUN2.snap ...] --out report.md [--maps maps.txt]
    python3 fieldscan.py --verify field_map.json RUN.snap [RUN.csv]

Scan: for every 4-byte word of the `player` object (0x0..0x1a53; the recorded
bytes 0x1a54..0x1fff are past the object, SNAPSHOT.md, and are masked from the
census) and of `body` (0x100): constant or changing; whether its values look
like floats, pointers (into a mapped range of `--maps`, a copy of the game's
/proc/<pid>/maps), small ints or flags; the rider states in which it changes;
Pearson correlation of its value (as f32) with position, velocity, yaw and
stick; how often its change per frame equals +-dt (a timer); and how often it
equals one of the reference signals exactly (a copy).

Verify: every entry of field_map.json with confidence "confirmed" whose name is
one of VERIFY's must agree with the telemetry CSV recorded beside the snapshot
(same stop, matched by frame) to 1e-5. Exit status 0 = pass.

Python 3 standard library only.
"""

import argparse
import array
import bisect
import csv
import json
import math
import os
import struct
import sys
from collections import Counter

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import snapshot  # noqa: E402

PLAYER_SIZE = 0x1A54            # the object's allocation size (SNAPSHOT.md)
SCAN = [("player", PLAYER_SIZE), ("body", 0x100)]
SAMPLE = 8000                   # records used for correlations / copies
SIGNALS = ["x", "y", "z", "vx", "vy", "vz", "yaw", "stick_x", "stick_y", "h"]
# h: the step the player update actually took, body+0x80 (the RK4 integrator's
# step, FUN_004efee0 stores it at 0x4efeee); it is the wall-clock frame time
# 0x6e222c, not G_DT (FIELD_MAP.md, "The player's step").
BODY_H = 0x80
TOL = 1e-5
NOT_RIDING = {0x04, 0x05, 0x06, 0x54}   # lying, paddling (prone) and wiped out

# name -> how to read it from a telemetry CSV row (verify). The CSV's x,y,z is
# the node's translation (tap_real.NODE_TRANSLATION), its yaw is from the
# node's row 0, its velocity is body momentum / mass.
VERIFY = {
    "node_position": ("vec3", lambda r, mass: (r["x"], r["y"], r["z"])),
    "momentum": ("vec3", lambda r, mass: (r["vx"] * mass, r["vy"] * mass, r["vz"] * mass)),
    "node_orientation": ("yaw", lambda r, mass: (r["yaw"],)),
}


def f32(u):
    return struct.unpack("<f", struct.pack("<I", u))[0]


def floatish(u):
    if u == 0:
        return True
    e = (u >> 23) & 0xFF
    return 0x40 <= e <= 0x9E        # |v| in ~[1e-19, 1e10]


class Maps:
    def __init__(self, path):
        self.lo, self.hi = [], []
        if path:
            for line in open(path):
                a, b = line.split()[0].split("-")
                self.lo.append(int(a, 16))
                self.hi.append(int(b, 16))

    def __contains__(self, u):
        if not self.lo:                    # heuristic without a map
            return 0x400000 <= u < 0x80000000 and u % 4 == 0 and not floatish(u)
        i = bisect.bisect_right(self.lo, u) - 1
        return i >= 0 and u < self.hi[i] and u >= 0x10000


def signals(rec):
    m = struct.unpack("<16f", rec.regions["node"])
    mass = struct.unpack_from("<f", rec.regions["body"], 0)[0]
    mom = struct.unpack_from("<3f", rec.regions["body"], 0x6C)
    v = [c / mass for c in mom] if mass else [0.0] * 3
    return [m[12], m[13], m[14], v[0], v[1], v[2], math.atan2(-m[2], -m[0]),
            rec.stick_x, rec.stick_y, struct.unpack_from("<f", rec.regions["body"], BODY_H)[0]]


def pearson(a, b):
    n = len(a)
    if n < 3:
        return 0.0
    ma, mb = sum(a) / n, sum(b) / n
    sab = saa = sbb = 0.0
    for x, y in zip(a, b):
        dx, dy = x - ma, y - mb
        sab += dx * dy
        saa += dx * dx
        sbb += dy * dy
    return sab / math.sqrt(saa * sbb) if saa > 0 and sbb > 0 else 0.0


def load(paths):
    """Rider records of every file, as lists per file."""
    runs = []
    for p in paths:
        _, recs = snapshot.read(p)
        runs.append((p, [r for r in recs if not r.flags & snapshot.NO_RIDER]))
    return runs


def scan(runs, maps):
    total = sum(len(rs) for _, rs in runs)
    out = {}
    for region, size in SCAN:
        nw = size // 4
        # Pass 1: OR of XORs against the first record: which words ever change.
        first = None
        acc = 0
        for _, rs in runs:
            for r in rs:
                b = int.from_bytes(r.regions[region][:size], "little")
                if first is None:
                    first = b
                acc |= b ^ first
        accb = acc.to_bytes(size, "little")
        firstb = first.to_bytes(size, "little") if first is not None else bytes(size)
        changing = [i for i in range(nw) if accb[4 * i:4 * i + 4] != b"\0\0\0\0"]
        # Pass 2: values of the changing words, with state, signals, dt.
        vals = {i: array.array("I") for i in changing}
        states, dts, hs, sig, brk = array.array("I"), array.array("f"), array.array("f"), [], []
        fmt = "<%dI" % nw
        for _, rs in runs:
            brk.append(len(states))
            for k, r in enumerate(rs):
                w = struct.unpack(fmt, r.regions[region][:size])
                for i in changing:
                    vals[i].append(w[i])
                states.append(struct.unpack_from("<I", r.regions["player"], 0x2C)[0])
                dts.append(r.dt)
                sig.append(signals(r))
                hs.append(sig[-1][-1])
        starts = set(brk)
        stride = max(1, total // SAMPLE)
        idx = list(range(0, total, stride))
        words = []
        for i in range(nw):
            off = 4 * i
            if i not in vals:
                u = struct.unpack_from("<I", firstb, off)[0]
                words.append({"offset": off, "changes": 0, "kind": kind_of([u], maps),
                              "value": u})
                continue
            v = vals[i]
            ch = Counter()
            nch = 0
            dtm = hm = ride = 0
            for k in range(1, len(v)):
                if k in starts or v[k] == v[k - 1]:
                    continue
                nch += 1
                ch[states[k]] += 1
                ride += states[k] not in NOT_RIDING
                if dts[k] > 0 and floatish(v[k]) and floatish(v[k - 1]):
                    d = f32(v[k]) - f32(v[k - 1])
                    if abs(abs(d) - dts[k]) < 2e-5:
                        dtm += 1
                    if abs(abs(d) - hs[k - 1]) < 2e-5 or abs(abs(d) - hs[k]) < 2e-5:
                        hm += 1
            distinct = Counter(v)
            kind = kind_of(list(distinct), maps)
            w = {"offset": off, "changes": nch, "kind": kind, "distinct": len(distinct),
                 "states": ch.most_common(6), "dt_steps": dtm, "h_steps": hm, "riding": ride,
                 "common": [u for u, _ in distinct.most_common(4)]}
            if kind == "f32":
                fv = [f32(v[k]) for k in idx]
                w["range"] = (min(fv), max(fv))
                corr = []
                eq = []
                for s, name in enumerate(SIGNALS):
                    sv = [sig[k][s] for k in idx]
                    corr.append((name, pearson(fv, sv)))
                    e = sum(abs(a - b) <= 1e-5 * max(1.0, abs(b)) for a, b in zip(fv, sv))
                    eq.append((name, e / len(idx)))
                w["corr"] = [(n, c) for n, c in corr if abs(c) >= 0.8]
                w["equals"] = [(n, e) for n, e in eq if e >= 0.5]
            words.append(w)
        out[region] = words
    return out, total


def kind_of(values, maps):
    """Guess a word's type from its distinct values."""
    nz = [u for u in values if u and u != 0x80000000]
    if not nz:
        return "small"
    fl = sum(floatish(u) for u in nz) / len(nz)
    if len(nz) > 8 and fl >= 0.95:          # many plausible floats: a float
        return "f32"
    if all(u in maps for u in nz):
        return "ptr"
    if all(u <= 0xFFFF for u in nz):
        if len(values) > 2 and all(bin(u).count("1") <= 2 for u in nz) and                 any(u > 0xFF and u & (u - 1) == 0 for u in nz):
            return "flags"
        return "small"
    if fl == 1:
        return "f32"
    return "mixed"


def fmtval(w):
    if w["kind"] == "f32" and "range" in w:
        return "%.5g .. %.5g" % w["range"]
    if w["kind"] == "f32" and "value" in w:
        return "%.6g" % f32(w["value"])
    if "value" in w:
        return "0x%x" % w["value"]
    return ", ".join("0x%x" % u for u in w.get("common", []))


def report(runs, words, total, path):
    L = ["# fieldscan report", "",
         "Inputs (rider records only): " + ", ".join(
             "`%s` %d" % (os.path.basename(p), len(rs)) for p, rs in runs) +
         " -- %d records." % total, "",
         "Kinds: f32 (every value a plausible float), ptr (into a mapped range), "
         "small (<= 0xffff), flags (bit values), mixed. `player` is scanned over "
         "0x0..0x1a53 only; 0x1a54..0x1fff is past the object (masked). "
         "dt-steps / h-steps: changes whose size equals +-dt (G_DT) / +-h (the "
         "player's step, body+0x80). corr: |Pearson r| >= 0.8 with "
         "a signal (sampled). equals: fraction of sampled records where the word "
         "equals the signal (copy).", ""]
    for region, ws in words.items():
        c = Counter((w["changes"] > 0, w["kind"]) for w in ws)
        nchg = sum(1 for w in ws if w["changes"])
        nride = sum(1 for w in ws if w.get("riding"))
        L += ["## %s" % region, "",
              "%d words: %d constant, %d changing (%d of them while riding: a state "
              "other than 4, 5, 6, 0x54)." % (len(ws), len(ws) - nchg, nchg, nride),
              "Changing by kind: " + ", ".join("%s %d" % (k, n) for (ch, k), n in
                                               sorted(c.items()) if ch) + ".", "",
              "| off | kind | changes | riding | distinct | values | states (changes) | dt-steps | h-steps | corr | equals |",
              "|---|---|---|---|---|---|---|---|---|---|---|"]
        for w in ws:
            if not w["changes"]:
                continue
            L.append("| 0x%x | %s | %d | %d | %d | %s | %s | %d | %d | %s | %s |" % (
                w["offset"], w["kind"], w["changes"], w["riding"], w["distinct"], fmtval(w),
                " ".join("%x:%d" % s for s in w["states"]), w["dt_steps"], w["h_steps"],
                " ".join("%s %.2f" % c for c in w.get("corr", [])),
                " ".join("%s %.2f" % e for e in w.get("equals", []))))
        L += ["", "Constant words (nonzero):", ""]
        L.append(", ".join("0x%x=%s" % (w["offset"], fmtval(w)) for w in ws
                           if not w["changes"] and w["value"]))
        L.append("")
    with open(path, "w") as f:
        f.write("\n".join(L) + "\n")


def read_csv(path):
    rows = {}
    with open(path) as f:
        lines = [l for l in f if not l.startswith("#")]
    for r in csv.DictReader(lines):
        try:
            rows[int(r["frame"])] = {k: float(r[k]) for k in
                                     ("x", "y", "z", "vx", "vy", "vz", "yaw")}
        except (ValueError, TypeError):
            continue
    return rows


def verify(map_path, snap, csv_path):
    entries = json.load(open(map_path))
    csv_path = csv_path or os.path.splitext(snap)[0] + ".csv"
    rows = read_csv(csv_path)
    checks = [e for e in entries if e["confidence"] == "confirmed" and e["name"] in VERIFY]
    for e in entries:      # confirmed position-like entries the CSV does not carry
        if e["confidence"] == "confirmed" and e["name"] not in VERIFY and                 any(k in e["name"] for k in ("position", "momentum", "yaw")):
            print("SKIP %s (%s+0x%x): not a telemetry column (the CSV's x,y,z is the "
                  "node's translation)" % (e["name"], e["region"], e["offset"]))
    if not checks:
        print("FAIL no confirmed entry named %s" % sorted(VERIFY))
        return 1
    _, recs = snapshot.read(snap)
    stats = {e["name"]: [0, 0, 0.0] for e in checks}
    for r in recs:
        if r.flags & snapshot.NO_RIDER or r.frame not in rows:
            continue
        row = rows[r.frame]
        mass = struct.unpack_from("<f", r.regions["body"], 0)[0]
        for e in checks:
            kind, want = VERIFY[e["name"]]
            reg = r.regions[e["region"]]
            if kind == "vec3":
                got = struct.unpack_from("<3f", reg, e["offset"])
            else:
                m = struct.unpack_from("<3f", reg, e["offset"])   # row 0; nose = -row 0
                got = (math.atan2(-m[2], -m[0]),)
            exp = want(row, mass)
            err = max(abs(a - b) if kind == "vec3" else
                      abs((a - b + math.pi) % (2 * math.pi) - math.pi)
                      for a, b in zip(got, exp))
            s = stats[e["name"]]
            s[0] += 1
            s[1] += err <= TOL
            s[2] = max(s[2], err)
    bad = 0
    for e in checks:
        n, ok, worst = stats[e["name"]]
        good = n > 0 and ok == n
        bad += not good
        print("%s %d/%d  %s (%s+0x%x) vs %s, max error %.2g" % (
            "PASS" if good else "FAIL", ok, n, e["name"], e["region"], e["offset"],
            os.path.basename(csv_path), worst))
    return 1 if bad else 0


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("snaps", nargs="*")
    ap.add_argument("--out", help="report path (.md)")
    ap.add_argument("--maps", help="copy of the game's /proc/<pid>/maps")
    ap.add_argument("--json", help="also write the per-word statistics as JSON")
    ap.add_argument("--verify", metavar="FIELD_MAP", help="check field_map.json against a snap's CSV")
    a = ap.parse_args()
    if a.verify:
        if not a.snaps:
            ap.error("--verify needs a .snap (and optionally its .csv)")
        sys.exit(verify(a.verify, a.snaps[0], a.snaps[1] if len(a.snaps) > 1 else None))
    if not a.snaps or not a.out:
        ap.error("give .snap files and --out")
    runs = load(a.snaps)
    words, total = scan(runs, Maps(a.maps))
    report(runs, words, total, a.out)
    if a.json:
        with open(a.json, "w") as f:
            json.dump(words, f)
    for region, ws in words.items():
        n = sum(1 for w in ws if w["changes"])
        print("%s: %d words, %d constant, %d changing, %d while riding" % (
            region, len(ws), len(ws) - n, n, sum(1 for w in ws if w.get("riding"))))
    print("report: %s" % a.out)


if __name__ == "__main__":
    main()
