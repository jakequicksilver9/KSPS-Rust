"""Compare how the real game and the rebuild respond to the same inputs.

Run over a real-game recording and the rebuild's replay of it
(KSPS_INPUT_REPLAY with KSPS_REPLAY_RESEED, so every ride starts from the real
row). Every quantity is computed by one function from positions and `t` alone,
over each file in turn: velocity is the central difference of position, the
path heading is atan2(vz, vx) of that velocity, its rate is the central
difference of the heading, and acceleration is the central difference of the
velocity. Neither side's own velocity column is used (the real one is momentum,
5-6% larger than the position's derivative; the rebuild's is a state velocity).

Usage:
    python -I tools/compare/response.py REAL.csv REBUILD.csv [--segments 02>4a]
                                         [--window 2.0] [--out report.txt]

What it reports, per side, over the same frames:

  takeoff   from each 0x02 seed: how long 0x02 lasts on each side, the speed
            through it, and the first frames' velocity.
  coast     frames with no stick and no thrust, both standing on the water:
            acceleration along the crest (x), across the wave (z), along the
            path (speed change) and across it (curvature).
  turn      frames with the stick held left or right: the path's turn rate and
            curvature by speed, and by direction of travel.
  through   each held turn of 0.3 s or more: speed out over speed in.
  states    each ride's state sequence on both sides.

Python 3 standard library only.
"""

import argparse
import math
import os
import statistics
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import diff  # noqa: E402  (the same reader and the same ride segmentation)

STANDING = {0x4A, 0x1C, 0x3D, 0x32, 0x24, 0x23, 0x1D, 0x3E, 0x2F, 0x14, 0x35, 0x29, 0x2A}
HALF = 2  # rows either side for a central difference


def wrap(a):
    while a > math.pi:
        a -= 2 * math.pi
    while a < -math.pi:
        a += 2 * math.pi
    return a


def kinematics(rows):
    """Per row: velocity, speed, heading, heading rate, acceleration.

    One formula for both files. Rows with no position, a teleport or a gap in
    `t` around them get None.
    """
    n = len(rows)
    out = [None] * n
    vel = [None] * n
    for i in range(HALF, n - HALF):
        a, b = rows[i - HALF], rows[i + HALF]
        if a["pos"] is None or b["pos"] is None or rows[i]["pos"] is None:
            continue
        dt = b["t"] - a["t"]
        if dt <= 1e-4 or dt > 0.25:
            continue
        v = tuple((b["pos"][k] - a["pos"][k]) / dt for k in range(3))
        if math.sqrt(sum(c * c for c in v)) > diff.TELEPORT:
            continue
        vel[i] = v
    for i in range(2 * HALF, n - 2 * HALF):
        if vel[i] is None:
            continue
        va, vb = vel[i - HALF], vel[i + HALF]
        k = {"v": vel[i], "speed": math.hypot(vel[i][0], vel[i][2])}
        k["heading"] = math.atan2(vel[i][2], vel[i][0])
        if va is not None and vb is not None:
            dt = rows[i + HALF]["t"] - rows[i - HALF]["t"]
            if dt > 1e-4:
                acc = tuple((vb[c] - va[c]) / dt for c in range(3))
                k["acc"] = acc
                sa, sb = math.hypot(va[0], va[2]), math.hypot(vb[0], vb[2])
                if sa > 1.0 and sb > 1.0:
                    k["turn"] = math.degrees(wrap(math.atan2(vb[2], vb[0]) - math.atan2(va[2], va[0]))) / dt
                    k["dspeed"] = (sb - sa) / dt
                    k["curv"] = math.radians(k["turn"]) / k["speed"] if k["speed"] > 1.0 else None
        out[i] = k
    return out


def yaw_rate(rows):
    """Per row: the board's own yaw rate, deg/s, where the file has `yaw`."""
    out = [None] * len(rows)
    for i in range(HALF, len(rows) - HALF):
        a, b = rows[i - HALF], rows[i + HALF]
        ya, yb = a.get("yaw"), b.get("yaw")
        if ya is None or yb is None:
            continue
        dt = b["t"] - a["t"]
        if dt > 1e-4:
            out[i] = math.degrees(wrap(yb - ya)) / dt
    return out


def q(values, p):
    if not values:
        return None
    v = sorted(values)
    return v[int((len(v) - 1) * p)]


def fmt(x, w=7, d=2):
    return "-".rjust(w) if x is None else f"{x:{w}.{d}f}"


def dist3(values):
    return f"p10 {fmt(q(values, 0.1))} p50 {fmt(q(values, 0.5))} p90 {fmt(q(values, 0.9))}  n {len(values)}"


def load_yaw(track):
    """diff.Track drops unknown columns; read `yaw` back by frame."""
    yaw = {}
    cols = None
    with open(track.path, encoding="utf-8") as f:
        for line in f:
            if line.startswith("#") or not line.strip():
                continue
            cells = line.strip().split(",")
            if cols is None:
                cols = [c.strip().lower() for c in cells]
                if "yaw" not in cols:
                    return
                iy, iframe = cols.index("yaw"), cols.index("frame")
                continue
            if len(cells) > iy and cells[iy]:
                try:
                    yaw[int(float(cells[iframe]))] = float(cells[iy])
                except ValueError:
                    pass
    for r in track.rows:
        r["yaw"] = yaw.get(r["frame"])


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("real")
    ap.add_argument("rebuild")
    ap.add_argument("--segments", default="02", help="ride starts, as KSPS_REPLAY_RESEED (default 02)")
    ap.add_argument("--window", type=float, default=2.0, help="seconds after each seed to compare (default 2)")
    ap.add_argument("--out", help="also write the report here")
    args = ap.parse_args(argv)

    real = diff.Track(args.real, "real")
    reb = diff.Track(args.rebuild, "rebuild")
    load_yaw(real)
    load_yaw(reb)
    match = diff.matched_rows(real, reb)
    # Put the rebuild's rows in the real file's order, one per real row.
    pairs_rows = [(r, match.get(r["frame"])) for r in real.rows]
    rr = [p[0] for p in pairs_rows]
    ob = [p[1] if p[1] is not None else {"pos": None, "t": p[0]["t"], "state": None, "airborne": None, "yaw": None}
          for p in pairs_rows]
    # The rebuild's rows carry their own t; use the real one so both differences run on one clock.
    ob = [dict(o, t=r["t"]) for r, o in zip(rr, ob)]
    kr, kb = kinematics(rr), kinematics(ob)
    yr, yb = yaw_rate(rr), yaw_rate(ob)
    segs = diff.ride_segments(real, args.segments)
    index = {id(r): i for i, r in enumerate(real.rows)}
    lines = []
    say = lines.append
    say(f"real: {args.real}")
    say(f"rebuild: {args.rebuild}")
    say(f"{len(segs)} rides from transitions {args.segments}; window {args.window:.1f}s after each seed unless said")
    say("All rates from positions and t, one formula for both sides (central differences over "
        f"+-{HALF} rows); x along the crest, z across the wave.")
    say("")

    def window(s0, e, secs):
        t0 = rr[s0]["t"]
        return [i for i in range(s0, e + 1) if rr[i]["t"] - t0 <= secs]

    # ---------------------------------------------------------------- states
    say("STATES: each ride's sequence, first 3 s (state:seconds)")
    for k, (s0, e) in enumerate(segs):
        idx = window(s0, e, 3.0)
        for name, rows in (("real", rr), ("rebuild", ob)):
            runs = []
            for i in idx:
                st = rows[i]["state"]
                if runs and runs[-1][0] == st:
                    runs[-1][2] = rows[i]["t"]
                else:
                    runs.append([st, rows[i]["t"], rows[i]["t"]])
            text = " ".join(f"{(s if s is not None else -1):02x}:{b - a + 0.02:.2f}" for s, a, b in runs)
            say(f"  ride {k:2d} {name:7s} {text}")
    say("")

    # ---------------------------------------------------------------- take-off
    if any(rr[s0]["state"] == 0x02 for s0, _ in segs):
        say("TAKE-OFF: from each 0x02 seed")
        say("  ride   02 lasts real/rebuild   speed@0  real@0.25 reb@0.25  real@0.5 reb@0.5  real@1.0 reb@1.0   speed when 4a starts real/rebuild")
        lasts_r, lasts_b = [], []
        for k, (s0, e) in enumerate(segs):
            if rr[s0]["state"] != 0x02:
                continue
            t0 = rr[s0]["t"]

            def lasting(rows):
                for i in range(s0, e + 1):
                    if rows[i]["state"] != 0x02:
                        return rows[i]["t"] - t0, i
                return None, None

            lr, ir = lasting(rr)
            lb, ib = lasting(ob)
            if lr is not None:
                lasts_r.append(lr)
            if lb is not None:
                lasts_b.append(lb)

            def sp(kk, tt):
                for i in range(s0, e + 1):
                    if rr[i]["t"] - t0 >= tt and kk[i] is not None:
                        return kk[i]["speed"]
                return None

            def sp_at(kk, i):
                if i is None:
                    return None
                for j in range(i, min(i + 6, len(kk))):
                    if kk[j] is not None:
                        return kk[j]["speed"]
                return None

            say(f"  {k:4d}   {fmt(lr, 6)} {fmt(lb, 6)}        {fmt(sp(kr, 0.0))}  {fmt(sp(kr, 0.25))} {fmt(sp(kb, 0.25))}  "
                f"{fmt(sp(kr, 0.5))} {fmt(sp(kb, 0.5))}  {fmt(sp(kr, 1.0))} {fmt(sp(kb, 1.0))}   {fmt(sp_at(kr, ir))} {fmt(sp_at(kb, ib))}")
        say(f"  0x02 duration: real {dist3(lasts_r)}")
        say(f"                 rebuild {dist3(lasts_b)}")
        say("")

    # ---------------------------------------------------------------- coast
    say(f"COAST: no stick, no thrust, both sides standing on the water, within {args.window:.1f}s of a seed")
    terms = {"ax": 0, "az": 2}
    coast = {"real": {k: [] for k in ("ax", "az", "dspeed", "turn", "speed")},
             "rebuild": {k: [] for k in ("ax", "az", "dspeed", "turn", "speed")}}
    for s0, e in segs:
        for i in window(s0, e, args.window):
            r = rr[i]
            if r["stick_x"] not in (0, 0.0) or (r["stick_y"] or 0) != 0:
                continue
            ok = all(rows[i]["state"] in STANDING and rows[i]["airborne"] is False for rows in (rr, ob))
            if not ok:
                continue
            for name, kk in (("real", kr), ("rebuild", kb)):
                x = kk[i]
                if x is None or "acc" not in x:
                    continue
                for key, c in terms.items():
                    coast[name][key].append(x["acc"][c])
                if "dspeed" in x:
                    coast[name]["dspeed"].append(x["dspeed"])
                    coast[name]["turn"].append(x["turn"])
                coast[name]["speed"].append(x["speed"])
    for key, label in (("ax", "accel along the crest, x"), ("az", "accel across the wave, z"),
                       ("dspeed", "d(speed)/dt"), ("turn", "path turn rate, deg/s"), ("speed", "speed")):
        say(f"  {label:28s} real    {dist3(coast['real'][key])}")
        say(f"  {'':28s} rebuild {dist3(coast['rebuild'][key])}")
    # Across-wave acceleration by direction of travel across the face: the
    # wave's pull shows as the sign of az when moving up the face against
    # moving down it.
    for name, kk in (("real", kr), ("rebuild", kb)):
        up, down = [], []
        for s0, e in segs:
            for i in window(s0, e, args.window):
                r = rr[i]
                if r["stick_x"] not in (0, 0.0) or (r["stick_y"] or 0) != 0:
                    continue
                if not all(rows[i]["state"] in STANDING and rows[i]["airborne"] is False for rows in (rr, ob)):
                    continue
                x = kk[i]
                if x is None or "acc" not in x:
                    continue
                (up if x["v"][2] > 0 else down).append(x["acc"][2])
        say(f"  az while moving +z / -z      {name:7s} +z {dist3(up)}")
        say(f"  {'':28s} {'':7s} -z {dist3(down)}")
    say("")

    # ---------------------------------------------------------------- turn
    say("TURN: stick held left (-1) or right (+1), both standing on the water, whole ride to the wipe-out")
    say("  path turn rate deg/s (positive = x towards z), by speed of that side")
    bins = ((0, 4), (4, 8), (8, 12), (12, 99))
    turn = {}
    for s0, e in segs:
        for i in range(s0, e + 1):
            sx = rr[i]["stick_x"]
            if sx is None or sx == 0:
                continue
            # held: same stick for the HALF rows either side
            if any(rr[j]["stick_x"] != sx for j in range(max(0, i - HALF), min(len(rr), i + HALF + 1))):
                continue
            for name, rows, kk, yy in (("real", rr, kr, yr), ("rebuild", ob, kb, yb)):
                if rows[i]["state"] not in STANDING or rows[i]["airborne"] is not False:
                    continue
                x = kk[i]
                if x is None or "turn" not in x:
                    continue
                for lo, hi in bins:
                    if lo <= x["speed"] < hi:
                        d = "+x" if x["v"][0] > 0 else "-x"
                        turn.setdefault((name, int(sx), (lo, hi)), []).append(x["turn"])
                        turn.setdefault((name, int(sx), d), []).append(x["turn"])
                        if x.get("curv") is not None:
                            turn.setdefault((name, int(sx), "curv"), []).append(x["curv"])
                        if yy[i] is not None:
                            turn.setdefault((name, int(sx), "yaw"), []).append(yy[i])
    for sx in (-1, 1):
        for b in bins + ("+x", "-x"):
            for name in ("real", "rebuild"):
                v = turn.get((name, sx, b), [])
                label = f"speed {b[0]}-{b[1]}" if isinstance(b, tuple) else f"travelling {b}"
                say(f"  stick {sx:+d} {label:14s} {name:7s} {dist3(v)}")
        for name in ("real", "rebuild"):
            v = turn.get((name, sx, "curv"), [])
            say(f"  stick {sx:+d} {'curvature 1/u':14s} {name:7s} {dist3(v)}  (radius p50 "
                f"{fmt(1 / abs(q(v, 0.5)) if v and q(v, 0.5) else None)})")
        for name in ("real", "rebuild"):
            v = turn.get((name, sx, "yaw"), [])
            if v:
                say(f"  stick {sx:+d} {'board yaw rate':14s} {name:7s} {dist3(v)}")
    say("")

    # ---------------------------------------------------------------- through
    say("THROUGH A TURN: each run of a held stick of 0.3 s or more, standing on both sides; speed out / speed in")
    ratios = {"real": [], "rebuild": []}
    gains = {"real": [], "rebuild": []}
    for s0, e in segs:
        i = s0
        while i <= e:
            sx = rr[i]["stick_x"]
            j = i
            while j + 1 <= e and rr[j + 1]["stick_x"] == sx:
                j += 1
            if sx not in (None, 0, 0.0) and rr[j]["t"] - rr[i]["t"] >= 0.3:
                for name, rows, kk in (("real", rr, kr), ("rebuild", ob, kb)):
                    a = next((kk[m] for m in range(i, j) if kk[m] is not None), None)
                    b = next((kk[m] for m in range(j, i, -1) if kk[m] is not None), None)
                    if a is None or b is None or a["speed"] < 1.0:
                        continue
                    if any(rows[m]["state"] not in STANDING or rows[m]["airborne"] is not False for m in range(i, j + 1)):
                        continue
                    ratios[name].append(b["speed"] / a["speed"])
                    gains[name].append(b["speed"] - a["speed"])
            i = j + 1
    for name in ("real", "rebuild"):
        say(f"  {name:7s} ratio {dist3(ratios[name])}")
        say(f"  {'':7s} gain  {dist3(gains[name])}")
    say("")
    say("SLIP: board yaw minus the path's heading, degrees, standing on the water at over 3 u/s (files with yaw)")
    for name, rows, kk in (("real", rr, kr), ("rebuild", ob, kb)):
        slip = []
        for s0, e in segs:
            for i in range(s0, e + 1):
                x = kk[i]
                y = rows[i].get("yaw")
                if x is None or y is None or x["speed"] < 3.0:
                    continue
                if rows[i]["state"] not in STANDING or rows[i]["airborne"] is not False:
                    continue
                slip.append(math.degrees(wrap(y - x["heading"])))
        say(f"  {name:7s} {dist3(slip)}" + (f"  |slip| p50 {fmt(q([abs(s) for s in slip], 0.5))}" if slip else ""))
    text = "\n".join(lines)
    print(text)
    if args.out:
        with open(args.out, "w", encoding="utf-8") as f:
            f.write(text + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
