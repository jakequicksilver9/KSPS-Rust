"""Ablations of LEFTOVER.md 6 (the board update's 0x57 / zone-7 and 0xf
branches) and 3.2 (the settle's copy into the board node).

Each variant edits leftover_model.py's source in memory (one term removed
or replaced) and reruns the one-frame step on every 0x57-stay pair and
every 0xf pair of the coverage recordings. Inputs as check_leftover.py:
record N, N+1's stick/buttons/h, and N+1's query outputs (ORACLE-FED, inside
limits_model.board_general). Score: relative speed error | |v| - |v_rec| |
/ |v_rec| (p50, p95, max). A term that matters raises p95 well above the
base row's.

Usage: python ablate_leftover.py [--cache DIR]   (run from the worktree root)
Prints one line per variant and group.
"""
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
sys.path.insert(0, HERE)
import leftover_model as lo  # noqa: E402
import census_leftover as cen  # noqa: E402

lm = lo.lm
SRC = open(os.path.join(HERE, "leftover_model.py")).read()

VARIANTS = {
    "base": None,
    "no 2g' term": ("    if gp[2] > 0.0:\n        f = f - 2.0 * gp", "    if False:\n        f = f - 2.0 * gp"),
    "1 g' not 2 g'": ("        f = f - 2.0 * gp", "        f = f - 1.0 * gp"),
    "no mom.z clamp": ("    if s.mom[2] > 0.0:\n        s.mom = s.mom.copy(); s.mom[2] = 0.0", "    if False:\n        pass"),
    "drag on v - w": ("    vr = wa\n", "    vr = s.mom / s.mass - np.asarray(w, float); vr[0] += 0.5 * w[0]\n"),
    "keel on v - w": ('    keel = (wa - c * float(wa @ c)) * -beach["keel"]',
                      '    _v = s.mom / s.mass - np.asarray(w, float); _v[0] += 0.5 * w[0]; '
                      'keel = (_v - c * float(_v @ c)) * -beach["keel"]'),
    "no node copy": ("    am.settle(s, 1, h)\n    s.node_rows = s.Rm.copy()", "    am.settle(s, 1, h)"),
    "0xf generic forces": ("    if s.state == 0xf:\n        # 0x4b3268", "    if False:\n        # 0x4b3268"),
}

FILES = ("coverage_trestles_1", "coverage_wavehouse_1", "coverage_sebastian_2",
         "plan5_bog30_sebastian_1", "plan5_bog30_sebastian_2", "takeoff_sebastian_1") + cen.PLAN7


def main():
    cache = ".superpowers/lane/cache"
    if "--cache" in sys.argv:
        cache = sys.argv[sys.argv.index("--cache") + 1]
    recs = []
    for n in FILES:
        path = cen.snap_path(n)
        if not os.path.exists(path):
            continue
        r = lm.load(path, cache)
        if r.st.ndim < 1 or len(r.st) < 2:
            continue
        lo.sm.borrow_wave(r, cache)
        recs.append(r)
    for name, rep in VARIANTS.items():
        code = SRC
        if rep is not None:
            assert rep[0] in SRC, name
            code = SRC.replace(rep[0], rep[1])
        mod = type(sys)("lov")
        mod.__file__ = os.path.join(HERE, "leftover_model.py")
        exec(compile(code, "lov", "exec"), mod.__dict__)
        dv = {0x57: [], 0xf: []}
        for rec in recs:
            for k in range(len(rec.st) - 1):
                st = int(rec.st[k])
                if rec.md[k] != 2 or st not in (0x57, 0xf) or not rec.frame_ok(k):
                    continue
                s, o, p, status = mod.step(rec, k)
                if status not in ("full", "board-oracle") or s.state != st or o.state != st:
                    continue
                vr = np.linalg.norm(o.mom / o.mass)
                dv[st].append(abs(np.linalg.norm(s.mom / s.mass) - vr) / max(vr, 1e-6))
        for st, v in dv.items():
            if v:
                print("%-20s %-9s n %5d speed p50 %.2g p95 %.2g max %.2g" % (
                    name, "0x57 stay" if st == 0x57 else "0xf stay", len(v), np.percentile(v, 50),
                    np.percentile(v, 95), max(v)))


if __name__ == "__main__":
    main()
