"""Diff two ride telemetry CSVs with one formula.

Both files follow tools/compare/SCHEMA.md. Every figure printed for one side
is computed by the same function, with the same filters and the same sampling
interval, as the figure beside it for the other side. That is the whole point:
docs/ride-reference.md lists six past cases where two differently computed
numbers were compared, and this tool exists so that cannot happen again.

Usage:
    python -I tools/compare/diff.py A.csv B.csv [--html OUT.html] [--stride N]
                                                [--labels A,B] [--no-html]

The gap column is (A - B) / B, so put the rebuild first and the reference
second to read it as "how far the rebuild is off".

Sampling: the shipped demo replays carry one position every 4 frames and the
rebuild one every frame, and rates measured over different intervals are not
the same statistic (a reversal inside a 4-frame window cancels). So both
files are decimated to the coarser of their two position intervals before
anything is measured. --stride overrides it, in frames; --stride 1 on a
rebuild file reproduces the per-frame figures KSPS_RIDESTATS prints.

Python 3 standard library only.
"""

import argparse
import csv
import html
import math
import os
import statistics
import sys

TELEPORT = 60.0  # units per second; a step faster than this is a respawn, not motion
DEAD_BAND = 0.05  # units of z per step, the reversal test's dead band (takeoff's)
TURN_CEILING = 2000.0  # deg/s; takeoff and the harness both drop path turns above this


# ---------------------------------------------------------------------------
# Reading


class Track:
    """One telemetry file."""

    def __init__(self, path, label=None):
        self.path = path
        self.label = label or os.path.splitext(os.path.basename(path))[0]
        self.comments = []
        self.rows = []
        columns = None
        with open(path, newline="", encoding="utf-8") as f:
            for line in f:
                text = line.strip()
                if not text:
                    continue
                if text.startswith("#"):
                    self.comments.append(text[1:].strip())
                    continue
                cells = next(csv.reader([text]))
                if columns is None:
                    columns = [c.strip().lower() for c in cells]
                    continue
                row = {}
                for name, cell in zip(columns, cells):
                    row[name] = cell.strip()
                self.rows.append(self._typed(row))
        if columns is None:
            raise SystemExit(f"{path}: no header line")
        # The schema does not fix stick_y's sign, and the two sides differ:
        # the real game's tap writes the engine's control 3, -1 for up
        # (paddle), and the rebuild writes its thrust, +1 for up. Every
        # track is read with +1 meaning up, by what its header says.
        self.up_is_minus = any("-1 for up" in c for c in self.comments)
        if self.up_is_minus:
            for r in self.rows:
                if r["stick_y"] is not None:
                    r["stick_y"] = -r["stick_y"]
        self.buttons_spec = next((c.split(":", 1)[1].split("--")[0].strip()
                                  for c in self.comments if c.startswith("buttons:")), None)
        first = self.comments[0] if self.comments else ""
        self.source = "?"
        self.beach = "?"
        self.fps = 60.0
        for part in first.replace(";", ",").split(","):
            if ":" not in part:
                continue
            key, value = part.split(":", 1)
            key, value = key.strip().lower(), value.strip()
            if key == "source":
                self.source = value.split()[0] if value else "?"
            elif key == "beach":
                self.beach = value
            elif key == "fps":
                try:
                    self.fps = float(value.split()[0])
                except ValueError:
                    pass

    @staticmethod
    def _typed(row):
        def num(name):
            v = row.get(name, "")
            if v == "":
                return None
            try:
                return float(v)
            except ValueError:
                return None

        def hexnum(name):
            v = row.get(name, "")
            if v == "":
                return None
            try:
                return int(v, 16)
            except ValueError:
                return None

        x, y, z = num("x"), num("y"), num("z")
        air = row.get("airborne", "")
        frame = num("frame")
        return {
            "t": num("t"),
            "frame": int(frame) if frame is not None else None,
            "pos": (x, y, z) if None not in (x, y, z) else None,
            "state": hexnum("state"),
            "zone": hexnum("zone"),
            "airborne": None if air == "" else air == "1",
            "stick_x": num("stick_x"),
            "stick_y": num("stick_y"),
            "buttons": hexnum("buttons"),
        }

    def position_stride(self):
        """The usual frame interval between rows that carry a position."""
        frames = [r["frame"] for r in self.rows if r["pos"] is not None and r["frame"] is not None]
        gaps = [b - a for a, b in zip(frames, frames[1:]) if b > a]
        if not gaps:
            return 1
        return max(1, int(statistics.median(gaps)))


def frames_at(track, stride):
    """The position rows on the common sampling interval.

    Rows are kept where (frame - first) is a multiple of `stride`. Each kept
    row is a dict with t, frame, pos, airborne, zone, state.
    """
    rows = [r for r in track.rows if r["pos"] is not None and r["frame"] is not None]
    if not rows:
        return []
    f0 = rows[0]["frame"]
    return [r for r in rows if (r["frame"] - f0) % stride == 0]


CLOCK = "t"  # "t": the files' own clock; "frames": frame count over the nominal rate


def pairs(frames, stride, fps):
    """Consecutive kept rows exactly `stride` frames apart, with their dt."""
    out = []
    for a, b in zip(frames, frames[1:]):
        if b["frame"] - a["frame"] != stride:
            continue
        dt = None
        if CLOCK == "t" and a["t"] is not None and b["t"] is not None and b["t"] > a["t"]:
            dt = b["t"] - a["t"]
        if dt is None:
            dt = stride / fps
        out.append((a, b, dt))
    return out


def dist(p, q):
    return math.sqrt(sum((p[k] - q[k]) ** 2 for k in range(3)))


def teleport(a, b, dt):
    return dist(a["pos"], b["pos"]) / dt > TELEPORT


def on_water(r):
    return r["airborne"] is False


# ---------------------------------------------------------------------------
# The one formula. Everything both sides are scored on is computed here.


def pct(values, p):
    """takeoff's percentile: sorted, index floor((n - 1) * p)."""
    if not values:
        return None
    v = sorted(values)
    return v[int((len(v) - 1) * p)]


def measure(track, stride):
    fps = track.fps
    frames = frames_at(track, stride)
    ps = pairs(frames, stride, fps)
    m = {"stride": stride, "frames": len(frames)}

    speed, along, cross, rise = [], [], [], []
    for a, b, dt in ps:
        if not (on_water(a) and on_water(b)) or teleport(a, b, dt):
            continue
        pa, pb = a["pos"], b["pos"]
        speed.append(dist(pa, pb) / dt)
        along.append(abs(pb[0] - pa[0]) / dt)
        rise.append(abs(pb[1] - pa[1]) / dt)
        cross.append(abs(pb[2] - pa[2]) / dt)
    m["speed"] = speed
    m["along"] = along
    m["cross"] = cross
    m["rise"] = rise
    mz, my = pct(cross, 0.5), pct(rise, 0.5)
    m["dydz"] = (my / mz) if mz else None

    # The path's own turn and radius, takeoff's formula: the rate the (x, z)
    # direction of travel changes, and step length over the angle.
    for key, water_only in (("water", True), ("every", False)):
        turn, radius = [], []
        prev = None
        last = None
        for a, b, dt in ps:
            if last is not a:
                prev = None  # a gap in the sampling breaks the chain
            last = b
            if teleport(a, b, dt) or (water_only and not (on_water(a) and on_water(b))):
                prev = None
                continue
            dx = b["pos"][0] - a["pos"][0]
            dz = b["pos"][2] - a["pos"][2]
            length = math.hypot(dx, dz)
            if length <= 1e-3:
                continue
            ang = math.atan2(dz, dx)
            if prev is not None:
                d = ang - prev
                while d > math.pi:
                    d -= 2 * math.pi
                while d < -math.pi:
                    d += 2 * math.pi
                rate = math.degrees(abs(d)) / dt
                if rate < TURN_CEILING:
                    turn.append(rate)
                    if abs(d) > 1e-4:
                        radius.append(length / abs(d))
            prev = ang
        m["turn_" + key] = turn
        m["radius_" + key] = radius

    # How long a direction across the face is held: takeoff's reversal test.
    dwell = []
    sign = 0
    since = 0.0
    for a, b, dt in ps:
        if not (on_water(a) and on_water(b)) or teleport(a, b, dt):
            continue
        dz = b["pos"][2] - a["pos"][2]
        now = 1 if dz > DEAD_BAND else (-1 if dz < -DEAD_BAND else sign)
        since += dt
        if now != 0 and sign != 0 and now != sign:
            dwell.append(since)
            since = 0.0
        sign = now
    m["dwell"] = dwell

    # Air: share of sampled rows clear of the water, take-offs and flights.
    known = [r for r in frames if r["airborne"] is not None]
    m["air_share"] = (sum(1 for r in known if r["airborne"]) / len(known)) if known else None
    m["known_air"] = len(known)
    takeoffs, flights = 0, []
    flying = None
    for a, b, dt in ps:
        if on_water(a) and b["airborne"] is True:
            takeoffs += 1
            flying = dt
        elif flying is not None:
            if b["airborne"] is True:
                flying += dt
            else:
                if on_water(b):
                    flights.append(flying)
                flying = None
    m["takeoffs"] = takeoffs
    m["flights"] = flights
    duration = 0.0
    if len(frames) > 1 and frames[0]["t"] is not None and frames[-1]["t"] is not None:
        duration = frames[-1]["t"] - frames[0]["t"]
    m["duration"] = duration

    # Zones, on the water (takeoff's basis) and on every frame he is riding.
    def share(rows):
        counts = {}
        for r in rows:
            counts[r["zone"]] = counts.get(r["zone"], 0) + 1
        n = sum(counts.values())
        return {z: c / n for z, c in counts.items()} if n else {}

    m["zones_water"] = share([r for r in frames if on_water(r) and r["zone"] is not None])
    m["zones_riding"] = share(
        [r for r in frames if r["airborne"] is not None and r["zone"] is not None]
    )

    # Rides: runs of sampled rows with no respawn (teleport) or long gap in
    # them, and the x span each covers.
    rides = []
    current = []
    for i, r in enumerate(frames):
        if current:
            a = current[-1]
            gap = r["frame"] - a["frame"]
            dt = (r["t"] - a["t"]) if (r["t"] is not None and a["t"] is not None and r["t"] > a["t"]) else gap / fps
            if gap > 4 * stride or dist(a["pos"], r["pos"]) / max(dt, 1e-6) > TELEPORT:
                rides.append(current)
                current = []
        current.append(r)
    if current:
        rides.append(current)
    spans = []
    for ride in rides:
        if len(ride) * stride / fps < 2.0:
            continue  # a respawn's leftover, not a ride
        xs = [r["pos"][0] for r in ride]
        spans.append(max(xs) - min(xs))
    m["spans"] = spans

    # States over every row, not decimated: the state is per frame in both.
    counts = {}
    for r in track.rows:
        if r["state"] is not None:
            counts[r["state"]] = counts.get(r["state"], 0) + 1
    n = sum(counts.values())
    m["states"] = {s: c / n for s, c in counts.items()} if n else {}
    m["state_rows"] = n
    return m


# ---------------------------------------------------------------------------
# Reporting


def gap(a, b):
    if a is None or b is None:
        return ""
    if b == 0:
        return "" if a == 0 else "n/a"
    g = 100.0 * (a - b) / abs(b)
    return f"{g:+.0f}%"


def fmt(v, unit=""):
    if v is None:
        return "-"
    if unit == "%":
        return f"{100 * v:.1f}%"
    if unit == "s":
        return f"{v:.2f}s"
    return f"{v:.2f}"


def table(ma, mb, la, lb):
    """The 'Where the rebuild stands' metrics the columns support."""
    rows = []

    def add(name, va, vb, unit=""):
        rows.append((name, fmt(va, unit), fmt(vb, unit), gap(va, vb)))

    def p(m, key, q=0.5):
        return pct(m[key], q)

    add("crossing rate p50 (on water)", p(ma, "cross"), p(mb, "cross"))
    add("crossing rate p10", p(ma, "cross", 0.1), p(mb, "cross", 0.1))
    add("crossing rate p90", p(ma, "cross", 0.9), p(mb, "cross", 0.9))
    add("path radius p50 (every frame)", p(ma, "radius_every"), p(mb, "radius_every"))
    add("path radius p50 (on water)", p(ma, "radius_water"), p(mb, "radius_water"))
    add("along-crest rate p50", p(ma, "along"), p(mb, "along"))
    add("path turn p50 (every frame)", p(ma, "turn_every"), p(mb, "turn_every"))
    add("path turn p50 (on water)", p(ma, "turn_water"), p(mb, "turn_water"))
    add("path turn p90 (on water)", p(ma, "turn_water", 0.9), p(mb, "turn_water", 0.9))
    add("speed (displacement) p50", p(ma, "speed"), p(mb, "speed"))
    add("speed (displacement) p90", p(ma, "speed", 0.9), p(mb, "speed", 0.9))
    add("reverses across the face p50", p(ma, "dwell"), p(mb, "dwell"), "s")
    add("airborne share", ma["air_share"], mb["air_share"], "%")

    def per_min(m):
        return 60.0 * m["takeoffs"] / m["duration"] if m["duration"] > 0 else None

    add("take-offs per minute", per_min(ma), per_min(mb))
    add("flight p50", p(ma, "flights"), p(mb, "flights"), "s")
    add("change in height p50", p(ma, "rise"), p(mb, "rise"))
    add("change in height p90", p(ma, "rise", 0.9), p(mb, "rise", 0.9))
    add("dy/dz", ma["dydz"], mb["dydz"])
    add("covered per ride p50 (x span)", p(ma, "spans"), p(mb, "spans"))
    return rows


def render(rows, head):
    widths = [max(len(str(r[i])) for r in rows + [head]) for i in range(len(head))]
    out = []
    line = "  ".join(str(h).ljust(widths[i]) if i == 0 else str(h).rjust(widths[i]) for i, h in enumerate(head))
    out.append(line)
    out.append("  ".join("-" * w for w in widths))
    for r in rows:
        out.append(
            "  ".join(str(c).ljust(widths[i]) if i == 0 else str(c).rjust(widths[i]) for i, c in enumerate(r))
        )
    return "\n".join(out)


def share_rows(sa, sb, top=None):
    keys = sorted(set(sa) | set(sb), key=lambda k: -(sa.get(k, 0) + sb.get(k, 0)))
    if top:
        keys = keys[:top]
    return [
        (f"{k:#04x}" if k is not None else "-", fmt(sa.get(k, 0.0), "%"), fmt(sb.get(k, 0.0), "%"),
         gap(sa.get(k), sb.get(k)) if k in sa and k in sb else "")
        for k in keys
    ]


def shared_inputs(ta, tb):
    """Whether the two files were driven by the same inputs, frame for frame.

    Rows are aligned by frame offset from each file's first row. Returns
    (shared, compared frames).
    """
    def by_offset(t):
        rows = [r for r in t.rows if r["frame"] is not None]
        if not rows:
            return {}
        f0 = rows[0]["frame"]
        return {r["frame"] - f0: r for r in rows}

    ia, ib = by_offset(ta), by_offset(tb)
    # The real game's buttons are PC keys and the rebuild's are pad buttons;
    # when the two headers name their bits differently, only the sticks can
    # be compared.
    same_bits = ta.buttons_spec == tb.buttons_spec
    same = total = 0
    for k, ra in ia.items():
        rb = ib.get(k)
        if rb is None:
            continue
        if None in (ra["stick_x"], ra["stick_y"], rb["stick_x"], rb["stick_y"]):
            continue
        total += 1
        if (
            abs(ra["stick_x"] - rb["stick_x"]) < 1e-3
            and abs(ra["stick_y"] - rb["stick_y"]) < 1e-3
            and (not same_bits or (ra["buttons"] or 0) == (rb["buttons"] or 0))
        ):
            same += 1
    return total >= 60 and same >= 0.99 * total, total


def divergence(ta, tb):
    """Position distance against time, frame for frame by offset."""
    def by_offset(t):
        rows = [r for r in t.rows if r["frame"] is not None and r["pos"] is not None]
        if not rows:
            return {}, None
        f0 = rows[0]["frame"]
        return {r["frame"] - f0: r for r in rows}, rows[0]["t"]

    ia, t0 = by_offset(ta)
    ib, _ = by_offset(tb)
    out = []
    for k in sorted(set(ia) & set(ib)):
        ra, rb = ia[k], ib[k]
        t = (ra["t"] - t0) if (ra["t"] is not None and t0 is not None) else k / ta.fps
        out.append((t, dist(ra["pos"], rb["pos"])))
    return out


# ---------------------------------------------------------------------------
# Per-ride divergence


WIPED_OUT = (0x54, 0x53)  # the real game's wipe-out states, seen live at Sebastian


def parse_transitions(spec):
    """`02` or `02>4a`, comma separated, into [(from or None, to)]."""
    out = []
    for item in spec.split(","):
        item = item.strip()
        if not item:
            continue
        if ">" in item:
            a, b = item.split(">", 1)
            out.append((int(a, 16), int(b, 16)))
        else:
            out.append((None, int(item, 16)))
    return out


def ride_segments(track, spec, end_states=WIPED_OUT):
    """Rides in `track`: from each row whose state transition matches `spec`
    to the row before the next wipe-out state or the next ride start.

    Returns [(start_index, end_index)] into track.rows, end inclusive. This is
    the same rule KSPS_INPUT_REPLAY's KSPS_REPLAY_RESEED marks rows by, so the
    replay's seeds and these segments start on the same rows.
    """
    wants = parse_transitions(spec)
    rows = track.rows
    starts = []
    for i in range(1, len(rows)):
        p, h = rows[i - 1]["state"], rows[i]["state"]
        if p is None or h is None or p == h or rows[i]["pos"] is None or rows[i - 1]["pos"] is None:
            continue
        if any(to == h and (fr is None or fr == p) for fr, to in wants):
            starts.append(i)
    segs = []
    for k, s0 in enumerate(starts):
        nxt = starts[k + 1] if k + 1 < len(starts) else len(rows)
        e = s0
        while e + 1 < nxt and rows[e + 1]["state"] not in end_states:
            e += 1
        segs.append((s0, e))
    return segs


def matched_rows(ref, other):
    """`other`'s rows keyed by `ref`'s frame numbers.

    By frame number when the two files share them (a replay on a real file's
    clock writes the source's), else by frame offset from each first row.
    """
    by_frame = {r["frame"]: r for r in other.rows if r["frame"] is not None and r["pos"] is not None}
    shared_frames = sum(1 for r in ref.rows if r["frame"] in by_frame)
    if shared_frames < 0.5 * len(ref.rows):
        f0r = next((r["frame"] for r in ref.rows if r["frame"] is not None), 0)
        f0o = next((r["frame"] for r in other.rows if r["frame"] is not None), 0)
        by_frame = {r["frame"] - f0o + f0r: r for r in other.rows if r["frame"] is not None and r["pos"] is not None}
    return by_frame


def segment_divergence(ta, tb, spec):
    """Divergence per ride, re-seeded at each ride's start.

    The ride segments are found in the track whose source is real (else B).
    The distance that counts is horizontal, in the (x, z) plane: the real
    rider sits a constant height above the rebuild's water (0.87 at Sebastian;
    see KSPS_WAVE_FIT), so a 3-D distance would start at that offset. Height is
    reported beside it, as a difference of the two y's.
    """
    ref, other = (ta, tb) if ta.source == "real" and tb.source != "real" else (tb, ta)
    by_frame = matched_rows(ref, other)
    out = []
    for s0, e in ride_segments(ref, spec):
        start = ref.rows[s0]
        t0 = start["t"]
        series = []
        for r in ref.rows[s0:e + 1]:
            o = by_frame.get(r["frame"])
            if o is None or r["pos"] is None:
                continue
            dxz = math.hypot(r["pos"][0] - o["pos"][0], r["pos"][2] - o["pos"][2])
            dy = o["pos"][1] - r["pos"][1]
            series.append((r["t"] - t0, dxz, dy, r, o))
        if not series:
            continue

        def first_past(limit):
            return next((t for t, d, *_ in series if d > limit), None)

        def at(tt):
            near = [x for x in series if x[0] >= tt]
            return near[0] if near else None

        out.append({
            "start_t": t0,
            "start_state": start["state"],
            "length": series[-1][0],
            "end_state": ref.rows[e + 1]["state"] if e + 1 < len(ref.rows) else None,
            "past1": first_past(1.0),
            "past5": first_past(5.0),
            "at": {tt: at(tt) for tt in (0.5, 1.0, 2.0, 4.0)},
            "series": series,
        })
    return ref, other, out


def segment_report(ref, other, segs):
    lines = [f"Per ride ({len(segs)} rides in {ref.label}, re-seeded at each start); horizontal distance in x-z,"
             f" dy = {other.label} y - {ref.label} y:"]
    head = ("ride", "t0", "state", "length", "past 1", "past 5", "d@0.5s", "d@1s", "d@2s", "d@4s", "dy@1s", "end")
    rows = []
    for k, sgm in enumerate(segs):
        def d(tt):
            x = sgm["at"][tt]
            return f"{x[1]:.2f}" if x else "-"
        x1 = sgm["at"][1.0]
        rows.append((
            str(k), f"{sgm['start_t']:.2f}", f"{sgm['start_state']:#04x}", f"{sgm['length']:.2f}s",
            f"{sgm['past1']:.2f}s" if sgm["past1"] is not None else "never",
            f"{sgm['past5']:.2f}s" if sgm["past5"] is not None else "never",
            d(0.5), d(1.0), d(2.0), d(4.0),
            f"{x1[2]:+.2f}" if x1 else "-",
            f"{sgm['end_state']:#04x}" if sgm["end_state"] is not None else "end",
        ))
    lines.append(render(rows, head))
    p1 = sorted(s["past1"] for s in segs if s["past1"] is not None)
    p5 = sorted(s["past5"] for s in segs if s["past5"] is not None)
    if p1:
        lines.append(f"past 1 unit: median {p1[len(p1) // 2]:.2f}s over the {len(p1)} of {len(segs)} rides that part by 1"
                     " before the ride ends")
    if p5:
        lines.append(f"past 5 units: median {p5[len(p5) // 2]:.2f}s over the {len(p5)} of {len(segs)} rides that part by 5")
    return "\n".join(lines)


def segment_html(ta, ref, segs):
    cells = []
    cr = COLORS[0] if ref is ta else COLORS[1]
    co = COLORS[1] if ref is ta else COLORS[0]
    for k, sgm in enumerate(segs):
        ser = sgm["series"]
        path_r = [(x[3]["pos"][0], x[3]["pos"][2]) for x in ser]
        path_o = [(x[4]["pos"][0], x[4]["pos"][2]) for x in ser]
        plot = svg_plot([(cr, [path_r]), (co, [path_o])], 440, 300, "x", "z", equal=True)
        dist_plot = svg_plot([(co, [[(x[0], x[1]) for x in ser]])], 440, 160, "seconds since the seed", "x-z distance")
        cells.append(f'<div class="cell"><h3>ride {k}: t {sgm["start_t"]:.2f}, {sgm["length"]:.2f}s</h3>{plot}{dist_plot}</div>')
    return ("<h2>Per ride</h2><p>Each ride re-seeded from the real row at its start: top down, and the "
            "horizontal distance between the two riders.</p><div class=\"grid2\">" + "".join(cells) + "</div>")



# ---------------------------------------------------------------------------
# HTML


COLORS = ("#2a6fdb", "#e0731f")


def svg_plot(series, width, height, xlabel, ylabel, equal=False, xlim=None, ylim=None, invert_y=False):
    """Polylines in an SVG. `series` is [(color, [[(x, y), ...], ...])]."""
    pad_l, pad_r, pad_t, pad_b = 56, 12, 12, 36
    xs = [p[0] for _, segs in series for s in segs for p in s]
    ys = [p[1] for _, segs in series for s in segs for p in s]
    if not xs:
        return "<p>nothing to plot</p>"
    x0, x1 = xlim or (min(xs), max(xs))
    y0, y1 = ylim or (min(ys), max(ys))
    if x1 - x0 < 1e-9:
        x1 = x0 + 1
    if y1 - y0 < 1e-9:
        y1 = y0 + 1
    w, h = width - pad_l - pad_r, height - pad_t - pad_b
    if equal:
        scale = min(w / (x1 - x0), h / (y1 - y0))
        sx = sy = scale
    else:
        sx, sy = w / (x1 - x0), h / (y1 - y0)

    def px(x):
        return pad_l + (x - x0) * sx

    def py(y):
        return pad_t + ((y - y0) * sy if invert_y else h - (y - y0) * sy)

    parts = [f'<svg viewBox="0 0 {width} {height}" class="plot" role="img">']
    # axes and ticks
    parts.append(f'<rect x="{pad_l}" y="{pad_t}" width="{w}" height="{h}" class="frame"/>')
    for i in range(6):
        xv = x0 + (x1 - x0) * i / 5
        parts.append(f'<text x="{px(xv):.1f}" y="{height - 18}" class="tick" text-anchor="middle">{xv:.4g}</text>')
        yv = y0 + (y1 - y0) * i / 5
        parts.append(f'<text x="{pad_l - 6}" y="{py(yv) + 4:.1f}" class="tick" text-anchor="end">{yv:.4g}</text>')
        parts.append(f'<line x1="{pad_l}" x2="{pad_l + w}" y1="{py(yv):.1f}" y2="{py(yv):.1f}" class="grid"/>')
    parts.append(f'<text x="{pad_l + w / 2}" y="{height - 3}" class="axis" text-anchor="middle">{html.escape(xlabel)}</text>')
    parts.append(
        f'<text x="12" y="{pad_t + h / 2}" class="axis" text-anchor="middle" transform="rotate(-90 12 {pad_t + h / 2})">{html.escape(ylabel)}</text>'
    )
    for color, segs in series:
        for s in segs:
            if len(s) < 2:
                continue
            step = max(1, len(s) // 4000)
            pts = " ".join(f"{px(x):.1f},{py(y):.1f}" for x, y in s[::step])
            parts.append(f'<polyline points="{pts}" fill="none" stroke="{color}" stroke-width="1.2" stroke-opacity="0.85"/>')
    parts.append("</svg>")
    return "".join(parts)


def segments(track, key):
    """Position rows as polyline segments, broken at gaps and respawns."""
    segs, cur = [], []
    prev = None
    t0 = None
    for r in track.rows:
        if r["pos"] is None or r["frame"] is None:
            continue
        if t0 is None:
            t0 = r["t"] or 0.0
        if prev is not None:
            dt = (r["t"] - prev["t"]) if (r["t"] is not None and prev["t"] is not None) else 0
            if r["frame"] - prev["frame"] > 16 or (dt > 0 and dist(r["pos"], prev["pos"]) / dt > TELEPORT):
                segs.append(cur)
                cur = []
        t = (r["t"] - t0) if r["t"] is not None else r["frame"] / track.fps
        cur.append(key(r, t))
        prev = r
    if cur:
        segs.append(cur)
    return segs


STATE_PALETTE = (
    "#4e79a7", "#f28e2b", "#e15759", "#76b7b2", "#59a14f", "#edc948", "#b07aa1",
    "#ff9da7", "#9c755f", "#bab0ac", "#86bcb6", "#d37295", "#8cd17d", "#b6992d",
)


def state_strip(track, colors, width, t_max):
    runs = []
    t0 = None
    for r in track.rows:
        if r["state"] is None:
            continue
        t = r["t"] if r["t"] is not None else r["frame"] / track.fps
        if t0 is None:
            t0 = t
        t -= t0
        if runs and runs[-1][0] == r["state"]:
            runs[-1][2] = t
        else:
            runs.append([r["state"], t, t])
    h = 26
    pad_l = 56
    w = width - pad_l - 12
    parts = [f'<svg viewBox="0 0 {width} {h}" class="strip">']
    for i, (s, a, b) in enumerate(runs):
        end = runs[i + 1][1] if i + 1 < len(runs) else b
        x = pad_l + a / t_max * w
        ww = max(0.5, (end - a) / t_max * w)
        parts.append(
            f'<rect x="{x:.2f}" y="2" width="{ww:.2f}" height="{h - 4}" fill="{colors.get(s, "#888")}"><title>{s:#04x} at {a:.2f}s</title></rect>'
        )
    parts.append(f'<text x="{pad_l - 6}" y="{h / 2 + 4}" class="tick" text-anchor="end">{html.escape(track.label[:8])}</text>')
    parts.append("</svg>")
    return "".join(parts)


def write_html(path, ta, tb, ma, mb, text, div, shared, seg_out=None):
    la, lb = ta.label, tb.label
    top = svg_plot(
        [(COLORS[0], segments(ta, lambda r, t: (r["pos"][0], r["pos"][2]))),
         (COLORS[1], segments(tb, lambda r, t: (r["pos"][0], r["pos"][2])))],
        900, 420, "x (along the crest)", "z (across the wave)", equal=True,
    )
    height = svg_plot(
        [(COLORS[0], segments(ta, lambda r, t: (t, r["pos"][1]))),
         (COLORS[1], segments(tb, lambda r, t: (t, r["pos"][1])))],
        900, 260, "seconds", "y (height)",
    )
    states = sorted(set(ma["states"]) | set(mb["states"]), key=lambda s: -(ma["states"].get(s, 0) + mb["states"].get(s, 0)))
    colors = {s: STATE_PALETTE[i % len(STATE_PALETTE)] for i, s in enumerate(states)}

    def span(t):
        ts = [r["t"] for r in t.rows if r["t"] is not None]
        return (max(ts) - min(ts)) if ts else 1.0

    t_max = max(span(ta), span(tb), 1e-3)
    strips = state_strip(ta, colors, 900, t_max) + state_strip(tb, colors, 900, t_max)
    legend = "".join(
        f'<span class="key"><i style="background:{colors[s]}"></i>{s:#04x} '
        f'{100 * ma["states"].get(s, 0):.1f}% / {100 * mb["states"].get(s, 0):.1f}%</span>'
        for s in states[:24]
    )
    if div:
        div_svg = svg_plot([(COLORS[0], [div])], 900, 260, "seconds", "distance between the two riders")
        note = ("The two files carry the same inputs frame for frame, so this is how far the two "
                "trajectories drift apart under them.") if shared else (
                "The two files do <b>not</b> carry the same inputs (or one has none), so this distance "
                "is shown for reference only: it measures two different rides.")
        div_html = f"<h2>Divergence</h2><p>{note}</p>{div_svg}"
    else:
        div_html = ""
    if seg_out:
        div_html += segment_html(ta, seg_out[0], seg_out[2])
    doc = f"""<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Ride comparison</title>
<style>
:root {{ --bg:#fbfbfa; --fg:#1d1d1f; --muted:#6b6b70; --line:#d8d8dc; --panel:#ffffff; }}
@media (prefers-color-scheme: dark) {{ :root {{ --bg:#16171a; --fg:#e8e8ea; --muted:#9a9aa2; --line:#33343a; --panel:#1e1f23; }} }}
body {{ background:var(--bg); color:var(--fg); font:15px/1.45 system-ui, sans-serif; margin:0; padding:16px; }}
main {{ max-width:960px; margin:0 auto; }}
h1 {{ font-size:22px; margin:8px 0 4px; }} h2 {{ font-size:17px; margin:28px 0 6px; }}
p, .meta {{ color:var(--muted); }}
pre {{ background:var(--panel); border:1px solid var(--line); padding:12px; overflow-x:auto; font-size:12.5px; }}
.plot, .strip {{ width:100%; height:auto; display:block; background:var(--panel); border:1px solid var(--line); }}
.strip {{ border-top:none; }}
.frame {{ fill:none; stroke:var(--line); }} .grid {{ stroke:var(--line); stroke-width:0.5; }}
.tick {{ fill:var(--muted); font-size:11px; }} .axis {{ fill:var(--muted); font-size:12px; }}
.who i, .key i {{ display:inline-block; width:12px; height:12px; margin-right:5px; vertical-align:-1px; border-radius:2px; }}
.grid2 {{ display:grid; grid-template-columns:repeat(auto-fill, minmax(300px, 1fr)); gap:12px; }}
.cell h3 {{ font-size:14px; margin:6px 0; }}
.who {{ margin-right:18px; }} .key {{ display:inline-block; margin:2px 14px 2px 0; font-size:12.5px; }}
</style></head><body><main>
<h1>Ride comparison</h1>
<div class="meta"><span class="who"><i style="background:{COLORS[0]}"></i>A: {html.escape(la)} ({html.escape(ta.source)}, {html.escape(ta.beach)})</span>
<span class="who"><i style="background:{COLORS[1]}"></i>B: {html.escape(lb)} ({html.escape(tb.source)}, {html.escape(tb.beach)})</span></div>
<h2>Top down</h2><p>Wave grid frame, x along the crest, z across the wave; equal scale.</p>{top}
<h2>Height against time</h2>{height}
<h2>States</h2><p>A on top, B below. Shares are A / B over every row that carries a state.</p>{strips}<div>{legend}</div>
{div_html}
<h2>Figures</h2><pre>{html.escape(text)}</pre>
</main></body></html>
"""
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        f.write(doc)


# ---------------------------------------------------------------------------


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("a")
    ap.add_argument("b")
    ap.add_argument("--stride", type=int, help="sampling interval in frames (default: the coarser file's)")
    ap.add_argument("--labels", help="two labels, comma separated")
    ap.add_argument(
        "--clock",
        choices=("t", "frames"),
        default="t",
        help="time base for rates: the t column (default) or frames over the nominal rate, "
        "which is what the takeoff example uses",
    )
    ap.add_argument("--html", help="report path (default captures/compare/<A>_vs_<B>.html)")
    ap.add_argument("--no-html", action="store_true")
    ap.add_argument(
        "--segments",
        help="per-ride divergence: rides start at these state transitions in the real file "
        "(e.g. 02, or 02>4a), the same spec as KSPS_REPLAY_RESEED, and end at a wipe-out",
    )
    args = ap.parse_args(argv)

    global CLOCK
    CLOCK = args.clock
    labels = args.labels.split(",", 1) if args.labels else (None, None)
    ta, tb = Track(args.a, labels[0]), Track(args.b, labels[1])
    stride = args.stride or max(ta.position_stride(), tb.position_stride())
    ma, mb = measure(ta, stride), measure(tb, stride)

    lines = []
    lines.append(f"A: {ta.label}  ({ta.source}, {ta.beach}; {len(ta.rows)} rows, positions every {ta.position_stride()} frame(s))")
    lines.append(f"B: {tb.label}  ({tb.source}, {tb.beach}; {len(tb.rows)} rows, positions every {tb.position_stride()} frame(s))")
    if ta.beach != tb.beach:
        lines.append(f"WARNING: different beaches ({ta.beach} against {tb.beach}); compare Bells against Bells.")
    lines.append(
        f"Both measured every {stride} frame(s), time from {'the t column' if CLOCK == 't' else 'frames at the nominal rate'}; "
        f"on-water pairs only for rates, steps over {TELEPORT:.0f} units/s rejected."
    )
    lines.append(f"A: {ma['frames']} sampled rows over {ma['duration']:.1f}s, {len(ma['spans'])} ride(s); "
                 f"B: {mb['frames']} over {mb['duration']:.1f}s, {len(mb['spans'])} ride(s)")
    lines.append("")
    lines.append(render(table(ma, mb, ta.label, tb.label), ("metric", "A", "B", "A vs B")))
    lines.append("")
    lines.append("Not in the columns, so not compared here: board yaw (needs the rotation), off the face")
    lines.append("(needs the wave), crossing on steering frames only (needs the landing timer).")
    lines.append("")
    lines.append("Zones, share of on-water sampled rows:")
    lines.append(render(share_rows(ma["zones_water"], mb["zones_water"]), ("zone", "A", "B", "A vs B")))
    lines.append("")
    lines.append("Zones, share of every sampled row he is riding (on the water or in the air):")
    lines.append(render(share_rows(ma["zones_riding"], mb["zones_riding"]), ("zone", "A", "B", "A vs B")))
    lines.append("")
    lines.append(f"States, share of every row ({ma['state_rows']} against {mb['state_rows']}), top 16:")
    lines.append(render(share_rows(ma["states"], mb["states"], 16), ("state", "A", "B", "A vs B")))

    shared, compared = shared_inputs(ta, tb)
    div = divergence(ta, tb)
    lines.append("")
    if shared:
        lines.append(f"Inputs: shared, frame for frame over {compared} frames.")
        marks = []
        for limit in (0.1, 1.0, 10.0):
            hit = next((t for t, d in div if d > limit), None)
            marks.append(f"past {limit:g} unit(s) at {hit:.2f}s" if hit is not None else f"never past {limit:g}")
        lines.append("Divergence: " + ", ".join(marks) + ".")
        for at in (1.0, 5.0, 10.0, 30.0):
            near = [d for t, d in div if abs(t - at) < 0.5 / ta.fps + 1e-6]
            if near:
                lines.append(f"  at {at:4.0f}s: {near[0]:.3f} units")
    else:
        lines.append(f"Inputs: not shared ({compared} frames had inputs on both sides).")
    seg_out = None
    if args.segments:
        seg_out = segment_divergence(ta, tb, args.segments)
        lines.append("")
        lines.append(segment_report(*seg_out))
    text = "\n".join(lines)
    print(text)

    if not args.no_html:
        out = args.html
        if not out:
            root = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
            out = os.path.join(root, "captures", "compare", f"{ta.label}_vs_{tb.label}.html")
        write_html(out, ta, tb, ma, mb, text, div if div else None, shared, seg_out)
        print(f"\nreport: {out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
