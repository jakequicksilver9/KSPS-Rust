"""Compare two step scoreboards' "All files" tables: a port's landing gate.

    python tools/compare/scorediff.py <base.md> <new.md> [--family 0xNN,...]

A row outside the family regresses when its next-state % is lower than the
base's by more than 0.1, or its pos p95, speed p95 or yaw p95 is higher by
more than 1e-4, or it is gone from the new table. A family row regresses when
its next-state % is lower than the base's at all (its errors may move while
the port lands). Prints one line per family row with its finish-line-1
verdict (next state >= 99 %, pos p95 < 0.02, speed p95 < 0.02, at least 30
frames), one line per regression, and one summary line. Exit 1 on any
regression, 0 otherwise.
"""
import argparse
import sys

NEXT_SLACK = 0.1
ERR_SLACK = 1e-4
# Finish line 1 (spec section 6), as engine/score.rs judges a row.
FL1_NEXT = 99.0
FL1_POS = 0.02
FL1_SPEED = 0.02
MIN_FRAMES = 30
COLS = ("frames", "next", "pos50", "pos95", "speed95", "yaw95")


def norm(state):
    """`0x2A`, `2a`, `0x02a` -> `0x2a`; other names (`respawn`) as is."""
    s = state.strip().lower()
    try:
        return hex(int(s, 16))
    except ValueError:
        return s


def all_files(path):
    """The "All files" table of a scoreboard: {state: {col: value}}."""
    rows = {}
    inside = False
    with open(path, encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if line.startswith("## "):
                if inside:
                    break
                inside = line == "## All files"
                continue
            if not inside or not line.startswith("|"):
                continue
            cells = [c.strip() for c in line.strip("|").split("|")]
            if len(cells) < 8 or cells[0] == "state" or cells[0].startswith("-"):
                continue
            row = {"verdict": cells[7]}
            row["frames"] = int(cells[1])
            for k, c in zip(COLS[1:], cells[2:7]):
                row[k] = float(c)
            rows[norm(cells[0])] = row
    if not rows:
        raise SystemExit(f"{path}: no \"## All files\" table")
    return rows


def finish_line(r):
    if r["frames"] < MIN_FRAMES:
        return "too few to judge"
    miss = []
    if r["next"] < FL1_NEXT:
        miss.append(f"next {r['next']:.1f} < {FL1_NEXT}")
    if r["pos95"] >= FL1_POS:
        miss.append(f"pos p95 {r['pos95']:.4f} >= {FL1_POS}")
    if r["speed95"] >= FL1_SPEED:
        miss.append(f"speed p95 {r['speed95']:.4f} >= {FL1_SPEED}")
    return "meets finish line 1" if not miss else "below finish line 1 (" + "; ".join(miss) + ")"


def diff(base, new, family):
    """(family lines, regression lines, rows compared)."""
    fam_lines, bad = [], []
    compared = 0
    for state, b in base.items():
        n = new.get(state)
        if n is None:
            if state not in family:
                bad.append(f"REGRESSION {state}: row gone from the new table")
            continue
        compared += 1
        if state in family:
            if n["next"] < b["next"]:
                bad.append(f"REGRESSION {state} (family): next-state {n['next']:.1f} < base {b['next']:.1f}")
            continue
        # The table prints one decimal: compare the rounded drop, not floats.
        if round(b["next"] - n["next"], 6) > NEXT_SLACK:
            bad.append(f"REGRESSION {state}: next-state {n['next']:.1f} < base {b['next']:.1f}")
        for k, label in (("pos95", "pos p95"), ("speed95", "speed p95"), ("yaw95", "yaw p95")):
            if round(n[k] - b[k], 9) > ERR_SLACK:
                bad.append(f"REGRESSION {state}: {label} {n[k]:.4f} > base {b[k]:.4f}")
    for state in sorted(family, key=lambda s: (len(s), s)):
        n = new.get(state)
        if n is None:
            fam_lines.append(f"family {state}: no row in the new table")
            continue
        b = base.get(state)
        was = f" (base next {b['next']:.1f}, pos p95 {b['pos95']:.4f}, speed p95 {b['speed95']:.4f})" if b else " (no base row)"
        fam_lines.append(
            f"family {state}: {n['frames']} frames, next {n['next']:.1f}, pos p95 {n['pos95']:.4f}, "
            f"speed p95 {n['speed95']:.4f}: {finish_line(n)}{was}")
    return fam_lines, bad, compared


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("base")
    ap.add_argument("new")
    ap.add_argument("--family", default="", help="comma-separated state ids, e.g. 0x29,0x2a")
    a = ap.parse_args(argv)
    family = {norm(s) for s in a.family.split(",") if s.strip()}
    base, new = all_files(a.base), all_files(a.new)
    fam_lines, bad, compared = diff(base, new, family)
    for line in fam_lines + bad:
        print(line)
    others = compared - len(family & base.keys() & new.keys())
    print(f"scorediff: {'FAIL' if bad else 'OK'}: {compared} rows compared ({others} outside the family), "
          f"{len(bad)} regressions")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
