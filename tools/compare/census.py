#!/usr/bin/env python3
"""The census of the real rider's states and transitions over snapshot files.

    python3 tools/compare/census.py captures/compare/snap/*.snap --out captures/compare/census.md

Tables: every state id with frames, entries, median dwell and the beaches it
was seen on; every transition `from -> to` with its count and the keys held;
every action key with the transitions it was seen to cause. If a snapshot has a
`<name>.cells.json` beside it (written by coverage_real.py), the coverage
matrix is tabulated too.

Definitions (also printed at the top of the output):
- A record counts toward a state's frames when it has a rider and is not
  paused. Paused = PAUSED without DEMO: measured, a playing demo carries the
  PAUSED bit on every record while its dt is 1/60 (fm_demo3: 7256 DEMO|PAUSED
  records, all with dt > 0), so the bit does not stop a demo.
- A transition is a pair of consecutive records (frame N, N+1), both with a
  rider, neither paused, the second not WRITTEN, whose state ids differ.
- Its keys are the input of the second record: a key event sent at the stop of
  record k shows first in record k+1 (SNAPSHOT.md), and the simulation that
  produced record k+1's state ran with it. "-" = no key; "demo" = a DEMO record
  (the keyboard is not what a demo plays).
- Dwell: the length in frames of a run entered and left by a transition (runs
  cut by a file edge, a gap, a pause, a write or a missing rider are not
  dwells). Entries = transitions into the state.
- Key effects: at each press of a key (held in record k, not in k-1, k-1 and k
  consecutive), the first transition in records k .. k+WINDOW-1, or
  "no change" if none (also when a gap, write, pause or the file end cuts the
  window short: coverage_real trials record 30 frames after the press).
"""

import argparse
import json
import os
import statistics
import struct
import sys
from collections import Counter, defaultdict

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import snapshot  # noqa: E402

P_STATE, P_ZONE, P_AIRBORNE = 0x2C, 0xDB4, 0x454
BUTTON_NAMES = ["F", "J", "G", "C", "N", "M", "KP7", "KP9"]   # tap_real.BUTTON_CONTROLS
ARROWS = ["Left", "Right", "Up", "Down"]
KEYS = BUTTON_NAMES + ARROWS
WINDOW = 60


def skipped(rec):
    """No rider, or paused (PAUSED without DEMO)."""
    return bool(rec.flags & snapshot.NO_RIDER) or (
        rec.flags & (snapshot.PAUSED | snapshot.DEMO) == snapshot.PAUSED)


def keys_of(rec):
    """Key names held in a record: buttons by bit, arrows from the stick
    (stick_y -1 is Up, SNAPSHOT.md)."""
    out = [n for i, n in enumerate(BUTTON_NAMES) if rec.buttons >> i & 1]
    if rec.stick_x < 0:
        out.append("Left")
    elif rec.stick_x > 0:
        out.append("Right")
    if rec.stick_y < 0:
        out.append("Up")
    elif rec.stick_y > 0:
        out.append("Down")
    return out


def key_label(rec):
    if rec.flags & snapshot.DEMO:
        return "demo"
    return "+".join(keys_of(rec)) or "-"


class StateRow:
    def __init__(self):
        self.frames = 0
        self.entries = 0
        self.dwells = []
        self.beaches = set()
        self.zones = Counter()
        self.airborne = 0


class TransRow:
    def __init__(self):
        self.count = 0
        self.keys = Counter()
        self.beaches = set()


class Census:
    def __init__(self):
        self.states = defaultdict(StateRow)
        self.transitions = defaultdict(TransRow)
        self.key_effects = defaultdict(Counter)    # key -> (from, to) -> presses
        self.files = []
        self.cells = []                            # coverage trials

    def cut(self, presses):
        """Presses whose window a gap, write, pause or file end cut short:
        no transition was seen in the frames there were."""
        for k, frm, _ in presses:
            self.key_effects[k][(frm, None)] += 1
        return []

    def add(self, path):
        header, recs = snapshot.read(path)
        beach = header.get("beach") or "?"
        n = 0
        prev = None          # previous rider record (for transitions / presses)
        run = None           # [state, length, entered by a transition]
        presses = []         # [key, from_state, frames left]
        for r in recs:
            n += 1
            if skipped(r):
                run = None
                prev = None
                presses = self.cut(presses)
                continue
            pl = r.regions["player"]
            st = struct.unpack_from("<I", pl, P_STATE)[0]
            row = self.states[st]
            row.frames += 1
            row.beaches.add(beach)
            if len(pl) >= P_ZONE + 4 and not r.flags & snapshot.DEMO:
                row.zones[struct.unpack_from("<I", pl, P_ZONE)[0]] += 1
            if len(pl) > P_AIRBORNE and pl[P_AIRBORNE]:
                row.airborne += 1
            linked = (prev is not None and r.frame == prev[0].frame + 1
                      and not r.flags & snapshot.WRITTEN)
            changed = linked and st != prev[1]
            # presses: a key held now and not in the previous linked record
            if linked and not r.flags & snapshot.DEMO:
                was = set(keys_of(prev[0]))
                for k in keys_of(r):
                    if k not in was:
                        presses.append([k, prev[1], WINDOW])
            elif not linked:
                presses = self.cut(presses)
            if changed:
                t = self.transitions[(prev[1], st)]
                t.count += 1
                t.keys[key_label(r)] += 1
                t.beaches.add(beach)
                row.entries += 1
                if run and run[2]:
                    self.states[run[0]].dwells.append(run[1])
                for k, frm, _ in presses:
                    self.key_effects[k][(frm, st)] += 1
                presses = []
                run = [st, 1, True]
            elif linked and run:
                run[1] += 1
            else:
                run = [st, 1, False]
            left = []
            for p in presses:
                p[2] -= 1
                if p[2] <= 0:
                    self.key_effects[p[0]][(p[1], None)] += 1
                else:
                    left.append(p)
            presses = left
            prev = (r, st)
        self.cut(presses)
        self.files.append((path, beach, n))
        cells = os.path.splitext(path)[0] + ".cells.json"
        if os.path.exists(cells):
            with open(cells) as f:
                for c in json.load(f)["trials"]:
                    c["beach"] = beach
                    self.cells.append(c)


def sx(st):
    return "`%x`" % st


def render(c):
    out = ["# Census of the real rider", "",
           "Generated by `tools/compare/census.py`. Measured from the snapshot files "
           "listed below; definitions:", ""]
    out += ["- " + ln.strip("- ") for ln in __doc__.split("Definitions (also printed at the "
                                                         "top of the output):")[1]
            .strip().replace("\n  ", " ").split("\n")]
    out += ["", "## Files", "", "| file | beach | records |", "| --- | --- | --- |"]
    for path, beach, n in c.files:
        out.append("| `%s` | %s | %d |" % (os.path.basename(path), beach, n))
    out += ["", "## States", "",
            "| state | frames | entries | median dwell (frames) | airborne frames | "
            "top zones (live) | beaches |", "| --- | --- | --- | --- | --- | --- | --- |"]
    for st in sorted(c.states):
        r = c.states[st]
        md = "%g" % statistics.median(r.dwells) if r.dwells else "-"
        zones = ", ".join("%x:%d" % z for z in r.zones.most_common(3)) or "-"
        out.append("| %s | %d | %d | %s | %d | %s | %s |" % (
            sx(st), r.frames, r.entries, md, r.airborne, zones,
            ", ".join(sorted(r.beaches))))
    out += ["", "## Transitions", "", "| from → to | count | keys (on the frame) |",
            "| --- | --- | --- |"]
    for (a, b), t in sorted(c.transitions.items(), key=lambda kv: (-kv[1].count, kv[0])):
        keys = ", ".join(k if v == t.count else "%s ×%d" % (k, v)
                         for k, v in t.keys.most_common(6))
        if len(t.keys) > 6:
            keys += ", …"
        out.append("| %s → %s | %d | %s |" % (sx(a), sx(b), t.count, keys))
    out += ["", "## What each action key was seen to cause", "",
            "Per press, the first transition within %d frames (%s); "
            "\"no change\" if none." % (WINDOW, "1 s"), "",
            "| key | presses | effects (from → to ×presses) |", "| --- | --- | --- |"]
    for k in KEYS:
        eff = c.key_effects.get(k)
        if not eff:
            out.append("| %s | 0 | - |" % k)
            continue
        parts = []
        for (a, b), v in eff.most_common(12):
            parts.append("%s → %s ×%d" % (sx(a), "no change" if b is None else sx(b), v))
        if len(eff) > 12:
            parts.append("…")
        out.append("| %s | %d | %s |" % (k, sum(eff.values()), ", ".join(parts)))
    if c.cells:
        out += ["", "## Coverage matrix (coverage_real.py trials)", "",
                "Trials per cell (situation × key), all beaches and modifiers pooled; "
                "\"reached\" = the situation held when the key went down.", "",
                "| beach | situation | key | modifier | trials | reached | outcomes |",
                "| --- | --- | --- | --- | --- | --- | --- |"]
        agg = defaultdict(lambda: [0, 0, Counter()])
        for t in c.cells:
            a = agg[(t["beach"], t["situation"], t["key"], t["mod"] or "-")]
            a[0] += 1
            a[1] += bool(t.get("reached"))
            a[2][t.get("outcome", "?")] += 1
        for (beach, sit, key, mod), (n, ok, oc) in sorted(agg.items()):
            out.append("| %s | %s | %s | %s | %d | %d | %s |" % (
                beach, sit, key, mod, n, ok,
                ", ".join("%s ×%d" % kv for kv in oc.most_common(4))))
    return "\n".join(out) + "\n"


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("snaps", nargs="+")
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    c = Census()
    for p in a.snaps:
        c.add(p)
    with open(a.out, "w", encoding="utf-8") as f:
        f.write(render(c))
    print("%d files, %d states, %d transitions -> %s" % (
        len(c.files), len(c.states), len(c.transitions), a.out))


if __name__ == "__main__":
    main()
