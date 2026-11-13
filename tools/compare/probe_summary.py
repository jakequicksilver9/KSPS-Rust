"""Summarise the probe recordings (PROBES.md). Python 3 standard library.

    python -I tools/compare/probe_summary.py turn|coast|launch|limits [--csv captures/compare/...]

Reads captures/compare/real_sebastian_probe_<what>.csv (the tap) and its
_marks.csv (probe_real.py's trial events), cuts the tap into trials by the
marks' frame numbers, and prints per-trial and pooled numbers.
"""
import argparse
import csv
import math
import os
import statistics as st

REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
CAP = os.path.join(REPO, "captures", "compare")


def wrap(a):
    return (a + math.pi) % (2 * math.pi) - math.pi


def load(what):
    base = os.path.join(CAP, "real_sebastian_probe_%s" % what)
    rows = []
    with open(base + ".csv") as f:
        lines = [ln for ln in f if not ln.startswith("#")]
    for r in csv.DictReader(lines):
        try:
            d = {k: r[k] for k in r}
            for k in ("t", "x", "y", "z", "vx", "vy", "vz", "yaw", "dt", "rw_clock"):
                d[k] = float(r[k]) if r.get(k) not in (None, "") else None
            d["frame"] = int(r["frame"])
            d["st"] = int(r["state"], 16)
            d["zone"] = int(r["zone"], 16) if r["zone"] else None
            d["air"] = int(r["airborne"])
            d["sx"] = float(r["stick_x"]) if r["stick_x"] else 0.0
            d["sy"] = float(r["stick_y"]) if r["stick_y"] else 0.0
            d["btn"] = int(r["buttons"], 16) if r["buttons"] else 0
            rows.append(d)
        except (ValueError, KeyError, TypeError):
            pass
    marks = list(csv.DictReader(open(base + "_marks.csv")))
    for m in marks:
        m["frame"] = int(m["frame"])
        kv = {}
        for tok in m["detail"].split():
            if "=" in tok:
                k, v = tok.split("=", 1)
                kv[k] = v
        m["kv"] = kv
    return rows, marks


def span(rows, f0, f1):
    return [r for r in rows if f0 <= r["frame"] <= f1]


def hspeed(a, b):
    dt = b["t"] - a["t"]
    if dt <= 0:
        return None
    return math.hypot(b["x"] - a["x"], b["z"] - a["z"]) / dt


def rates(seg):
    """Per-pair yaw rate, path-heading rate and speed (position derivative)."""
    out = []
    for a, b in zip(seg, seg[1:]):
        dt = b["t"] - a["t"]
        if dt <= 0 or dt > 0.2:
            continue
        out.append(dict(t=b["t"], yr=wrap(b["yaw"] - a["yaw"]) / dt,
                        sp=math.hypot(b["x"] - a["x"], b["z"] - a["z"]) / dt,
                        hd=math.atan2(b["z"] - a["z"], b["x"] - a["x"]), r=b))
    return out


def med(v):
    return st.median(v) if v else float("nan")


def turn(rows, marks):
    trials = {}
    for m in marks:
        if m["event"].startswith("turn_"):
            tid = m["kv"].get("trial")
            trials.setdefault(tid, {})[m["event"]] = m
    out = []
    for tid, ev in sorted(trials.items(), key=lambda kv: int(kv[0])):
        if not {"turn_start", "turn_release", "turn_end"} <= set(ev):
            continue
        s, rl, e = ev["turn_start"], ev["turn_release"], ev["turn_end"]
        key, hold, d = s["kv"]["key"], float(s["kv"]["hold"]), int(s["kv"]["dir"])
        seg = span(rows, s["frame"] - 3, e["frame"])
        if len(seg) < 6:
            continue
        pre = [r for r in seg if r["frame"] <= s["frame"]]
        # Key onset: first row with the stick down.
        want = -1.0 if key == "Left" else 1.0
        on = next((i for i, r in enumerate(seg) if r["sx"] == want), None)
        off = next((i for i, r in enumerate(seg) if on is not None and i > on and r["sx"] != want),
                   None)
        if on is None or off is None:
            continue
        r0 = seg[on - 1] if on > 0 else seg[on]
        held = seg[on - 1:off + 1] if on > 0 else seg[on:off + 1]
        after = seg[off:]
        rh = rates(held)
        ra = rates(after)
        wet = [x for x in rh if not x["r"]["air"]]
        sp0 = hspeed(seg[max(0, on - 3)], seg[on]) if on >= 3 else None
        dyaw = sum(wrap(b["yaw"] - a["yaw"]) for a, b in zip(held, held[1:]))
        dyaw_after = sum(wrap(b["yaw"] - a["yaw"]) for a, b in zip(after, after[1:]))
        # latency: first row after onset with |yaw rate| > 1 in the key's sense
        sense = 1 if key == "Left" else -1
        lat = next((x["t"] - seg[on]["t"] for x in rh if x["yr"] * sense > 1.0), None)
        # settle after release: first pair with |yaw rate| < 0.5
        settle = next((x["t"] - seg[off]["t"] for x in ra if abs(x["yr"]) < 0.5), None)
        sts = []
        for r in seg[on:]:
            if not sts or sts[-1] != r["st"]:
                sts.append(r["st"])
        out.append(dict(
            trial=int(tid), key=key, hold=hold, dir=d, x0=r0["x"], z0=r0["z"], yaw0=r0["yaw"],
            speed0=sp0, held_s=seg[off]["t"] - seg[on]["t"], dyaw=dyaw,
            rate_med=med([x["yr"] for x in wet]), rate_p90=(sorted(abs(x["yr"]) for x in wet)[
                int(0.9 * (len(wet) - 1))] if wet else float("nan")),
            sp_end=(rh[-1]["sp"] if rh else None), dyaw_after=dyaw_after, latency=lat,
            settle=settle, air=any(r["air"] for r in seg[on:]),
            wipe=any(r["st"] == 0x54 for r in seg[on:]),
            states="-".join("%x" % v for v in sts[:12])))
    print("trial key   hold dir  x0     z0    yaw0   v0    held  dyaw   rate_med p90  v_end "
          "dyaw_after lat   settle air wipe states")
    for o in out:
        print("%3d   %-5s %.2f %+d %6.1f %5.1f %6.2f %5.1f %5.2f %+6.2f %+6.2f %5.2f %5s %+6.2f "
              "%5s %5s %d %d %s" % (
                  o["trial"], o["key"], o["hold"], o["dir"], o["x0"], o["z0"], o["yaw0"],
                  o["speed0"] or float("nan"), o["held_s"], o["dyaw"], o["rate_med"],
                  o["rate_p90"], "%.1f" % o["sp_end"] if o["sp_end"] else "-", o["dyaw_after"],
                  "%.2f" % o["latency"] if o["latency"] is not None else "-",
                  "%.2f" % o["settle"] if o["settle"] is not None else "-",
                  o["air"], o["wipe"], o["states"]))
    print()
    for key in ("Left", "Right"):
        for hold in (0.25, 0.5, 1.0, 2.0):
            g = [o for o in out if o["key"] == key and o["hold"] == hold]
            if not g:
                continue
            print("%-5s %.2f s: n=%2d  dyaw med %+.2f rad  rate med %+.2f rad/s  latency med %s  "
                  "settle med %s  dyaw after release med %+.2f  air %d wipe %d  v0 %.1f..%.1f" % (
                      key, hold, len(g), med([o["dyaw"] for o in g]),
                      med([o["rate_med"] for o in g]),
                      "%.2f" % med([o["latency"] for o in g if o["latency"] is not None]),
                      "%.2f" % med([o["settle"] for o in g if o["settle"] is not None]),
                      med([o["dyaw_after"] for o in g]), sum(o["air"] for o in g),
                      sum(o["wipe"] for o in g),
                      min(o["speed0"] or 99 for o in g), max(o["speed0"] or 0 for o in g)))
    return out


def coast(rows, marks):
    starts = [m for m in marks if m["event"] == "coast_start"]
    ends = [m for m in marks if m["event"] == "coast_end"]
    for s in starts:
        e = next((e for e in ends if e["kv"].get("ride") == s["kv"].get("ride")), None)
        if not e:
            continue
        seg = span(rows, s["frame"], e["frame"])
        if not seg:
            continue
        sts, zs = [], []
        for r in seg:
            if not sts or sts[-1][0] != r["st"]:
                sts.append((r["st"], r["t"] - seg[0]["t"]))
        rr = rates(seg)
        wipe = next((t for st_, t in sts if st_ == 0x54), None)
        inputs = sum(1 for r in seg if r["sx"] or r["sy"] or r["btn"])
        print("ride %s: %.1f game s, start x %.1f z %.1f yaw %.2f, wipe-out at %s s, x %.1f..%.1f "
              "z %.1f..%.1f, speed med %.1f max %.1f, rows with input %d/%d" % (
                  s["kv"].get("ride"), seg[-1]["t"] - seg[0]["t"], seg[0]["x"], seg[0]["z"],
                  seg[0]["yaw"], "%.1f" % wipe if wipe is not None else "never",
                  min(r["x"] for r in seg), max(r["x"] for r in seg),
                  min(r["z"] for r in seg), max(r["z"] for r in seg),
                  med([x["sp"] for x in rr if x["sp"] < 60]),
                  max([x["sp"] for x in rr if x["sp"] < 60] or [0]), inputs, len(seg)))
        print("   states (id @ s): " + " ".join("%x@%.1f" % (a, b) for a, b in sts[:25]))


def launch(rows, marks):
    trials = {}
    for m in marks:
        if m["event"].startswith("launch_"):
            trials.setdefault(m["kv"].get("trial"), {})[m["event"]] = m
    res = []
    for tid, ev in sorted(trials.items(), key=lambda kv: int(kv[0] or -1)):
        if "launch_start" not in ev or "launch_end" not in ev or "launch_aimed" not in ev:
            continue
        s, a, e = ev["launch_start"], ev["launch_aimed"], ev["launch_end"]
        seg = span(rows, a["frame"] - 2, e["frame"] + 5)
        if len(seg) < 3:
            continue
        i_air = next((i for i, r in enumerate(seg) if r["air"]), None)
        pre = seg[max(0, (i_air or len(seg)) - 6):(i_air if i_air is not None else len(seg))]
        top = max(seg[:i_air] if i_air else seg, key=lambda r: r["z"])
        rr = rates(pre)
        d = dict(trial=int(tid), ang=s["kv"]["ang"], mode=s["kv"]["mode"], appr=s["kv"]["appr"],
                 dir=s["kv"]["dir"], launched=i_air is not None)
        last = pre[-1] if pre else seg[-1]
        d.update(z_top=top["z"], y_top=top["y"], zone_top=top["zone"],
                 st_air=("%x" % seg[i_air]["st"]) if i_air is not None else "-",
                 last=last,
                 sp=med([x["sp"] for x in rr]) if rr else float("nan"),
                 vy=[r["vy"] for r in pre], zones=[r["zone"] for r in pre],
                 yaw=last["yaw"], sx=last["sx"], sy=last["sy"])
        sts = []
        for r in seg:
            if not sts or sts[-1] != r["st"]:
                sts.append(r["st"])
        d["states"] = "-".join("%x" % v for v in sts[:14])
        res.append(d)
        print("trial %3d ang %s %-7s %-4s dir %s launched %d  pre-launch (last 6 rows): "
              "zones %s  z %.2f y %.2f  speed %.1f  yaw %+.2f  vy %s  stick %g,%g | top z %.2f "
              "zone %s | air state %s | states %s" % (
                  d["trial"], d["ang"], d["mode"], d["appr"], d["dir"], d["launched"],
                  "/".join("%x" % z for z in d["zones"] if z is not None), last["z"], last["y"],
                  d["sp"], d["yaw"], ",".join("%.1f" % v for v in d["vy"][-3:] if v is not None),
                  d["sx"], d["sy"], d["z_top"], "%x" % d["zone_top"] if d["zone_top"] is not None
                  else "-", d["st_air"], d["states"]))
    return res


def limits(rows, marks):
    starts = {m["kv"].get("trial"): m for m in marks if m["event"] == "limits_start"}
    for m in marks:
        if m["event"] != "limits_end":
            continue
        s = starts.get(m["kv"].get("trial"))
        if not s:
            continue
        seg = span(rows, s["frame"], m["frame"])
        if not seg:
            continue
        sts, zs = [], []
        for r in seg:
            if not sts or sts[-1][0] != r["st"]:
                sts.append((r["st"], r["t"] - seg[0]["t"], r["x"], r["z"]))
            if not zs or zs[-1] != r["zone"]:
                zs.append(r["zone"])
        rr = rates(seg)
        print("trial %s %-5s: %.1f s, x %.1f..%.1f z %.1f..%.1f y max %.1f, speed med %.1f, "
              "air rows %d" % (
                  m["kv"].get("trial"), m["kv"].get("target"), seg[-1]["t"] - seg[0]["t"],
                  min(r["x"] for r in seg), max(r["x"] for r in seg),
                  min(r["z"] for r in seg), max(r["z"] for r in seg), max(r["y"] for r in seg),
                  med([x["sp"] for x in rr if x["sp"] < 60]), sum(r["air"] for r in seg)))
        print("   states: " + " ".join("%x@%.1f(x%.0f,z%.1f)" % v for v in sts[:20]))
        print("   zones: " + "-".join("%x" % z if z is not None else "?" for z in zs[:30]))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("what", choices=["turn", "coast", "launch", "limits"])
    a = ap.parse_args()
    rows, marks = load(a.what)
    {"turn": turn, "coast": coast, "launch": launch, "limits": limits}[a.what](rows, marks)


if __name__ == "__main__":
    main()
