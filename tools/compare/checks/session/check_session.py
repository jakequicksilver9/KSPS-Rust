"""Build the first rider frame from the account (account.py, SESSION_START.md)
and compare it, field by field, with the recordings.

The frame is built without the recording:
- EXACT and STEP values come from account.py (the binary's writers);
- POS (body x, z) and AXIS (P+0xe00, P+0xe14) come from the shipped files
  alone: `session_wave` (examples/session_wave.rs, build.sh) rebuilds the
  marker points 0x33/0x17/0x1d from the .WAVE grid, takes WAVEDATA
  +0x10/+0x14 and the grid box from the shipped wave and the break flag from
  BEACHDATA.DAT, for each beach and wave slot (0 at a session start).

Which records are compared, and on what they are selected:
- session starts: the last record of a run of wave-clock-0 records that
  follows a no-rider record inside the file, the clock ticking in the next
  frame (paused records count: the start is shown paused). Selected on the record flags and the wave clock only: no player or
  body field. A start held over several records counts once.
- respawns: state(k-1) = 0x54, state(k) = 4, consecutive. Selected on the
  state word 0x2c, which is therefore left out of their count.
- each file's first rider record, if it is in state 4 (selected on 0x2c):
  reported separately; it may or may not be a respawn frame.

What counts: only fields whose value comes from the binary or the shipped
files (label BINARY or SHIPPED) count towards the pass. Fields whose value
was read off the recordings (label MEASURED or FITTED) are reported as a
consistency check, not as proof. EXACT, POS and AXIS fail on any mismatch;
STEP within its tolerance at a session start, and is only reported at a
respawn (the record holds the frame's own board update, TAKEOFF.md 3.5);
LEFTOVER is only reported.

Usage:
  python check_session.py [files...] [--shipped FILE.jsonl | --example EXE] [--verbose]
Without --shipped, the session_wave example is run (EXE, or $SESSION_WAVE,
or the default build.sh work directory). Exit status 1 on a failure, 2 when
the shipped terms are not available.
"""
import json
import os
import struct
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(os.path.dirname(HERE)))   # tools/compare
sys.path.insert(0, HERE)
import snapshot  # noqa: E402
from account import FIELDS  # noqa: E402

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(HERE))))
sys.path.insert(0, os.path.dirname(os.path.dirname(HERE)))
import dataroot  # noqa: E402
GAME = dataroot.game()
SNAPS = dataroot.snap_dir()
DEFAULT_FILES = ["nullrider", "query_sebastian_1", "query_sebastian_long_1", "query_trestles_1",
                 "query_wavehouse_1", "query_wavehouse_2", "takeoff_sebastian_1", "takeoff_sebastian_2",
                 "takeoff_trestles_1", "takeoff_wavehouse_1"]
POS_TOL = 1e-4
AXIS_TOL = 1e-5
INDEPENDENT = ("BINARY", "SHIPPED")
SKIP = snapshot.NO_RIDER | snapshot.PAUSED | snapshot.WRITTEN
# Wave region words (SNAPSHOT.md): 0 clock, 8 rw_wave, 12 the flip flag 0x952a20.
W_CLOCK, W_SLOT, W_FLIP = 0, 8, 12


def read(buf, off, width):
    if width == "f32":
        return struct.unpack_from("<f", buf, off)[0]
    if width == "u32":
        return struct.unpack_from("<I", buf, off)[0]
    if width == "u16":
        return struct.unpack_from("<H", buf, off)[0]
    return buf[off]


def as_bits(v, width):
    return struct.unpack("<I", struct.pack("<f", v))[0] if width == "f32" else int(v)


def axis(m17, m1d, breaks):
    """FUN_004ae080: M+0xa94 (P+0xe00) = unit(m1d - m17 without its up part);
    M+0xaa0 (P+0xe0c..0xe14) = +-(M+0xa94 x up), minus when `breaks`."""
    d = [m1d[0] - m17[0], 0.0, m1d[2] - m17[2]]
    n = (d[0] ** 2 + d[2] ** 2) ** 0.5
    a = [d[0] / n, 0.0, d[2] / n]
    c = [-a[2], 0.0, a[0]]          # a x (0, 1, 0)
    return a, ([-x for x in c] if breaks else c)


# ---------------------------------------------------------------------------
# The shipped terms

def default_example():
    exe = os.environ.get("SESSION_WAVE")
    if exe:
        return exe
    base = os.path.join(os.environ.get("TMPDIR", "/tmp"), "ksps-session-checks", "target", "release", "examples")
    for name in ("session_wave", "session_wave.exe"):
        p = os.path.join(base, name)
        if os.path.exists(p):
            return p
    return None


def shipped_terms(path=None, exe=None, beaches=()):
    """{(BEACH, slot): {...}} from session_wave's JSON lines."""
    if path:
        lines = open(path).read().splitlines()
    else:
        exe = exe or default_example()
        if not exe or not beaches:
            return None
        out = subprocess.run([exe, "--game", GAME] + ["%s:0,1,2" % b for b in sorted(beaches)],
                             capture_output=True, text=True, check=True)
        lines = out.stdout.splitlines()
    terms = {}
    for line in lines:
        if line.strip():
            d = json.loads(line)
            terms[(d["beach"], d["slot"])] = d
    return terms


def want_terms(d):
    return {("body", 0x20): d["pos"][0], ("body", 0x28): d["pos"][2],
            ("player", 0xe00): d["axis_x"], ("player", 0xe14): d["axis2_z"]}


# ---------------------------------------------------------------------------
# The recordings, streamed

class Rec:
    __slots__ = ("k", "frame", "flags", "P", "B", "W")

    def __init__(self, k, r):
        g = r.regions or {}
        self.k, self.frame, self.flags = k, r.frame, r.flags
        self.P, self.B, self.W = g.get("player"), g.get("body"), g.get("wave")

    def live(self):
        return not self.flags & snapshot.NO_RIDER and self.P is not None

    def w(self, i, fmt="<I"):
        return struct.unpack_from(fmt, self.W, 4 * i)[0] if self.W else None

    def state(self):
        return struct.unpack_from("<I", self.P, 0x2c)[0]


def header(path):
    with open(path, "rb") as f:
        head = f.read(12)
        (hlen,) = struct.unpack_from("<I", head, 8)
        return json.loads(f.read(hlen).decode("utf-8"))


def consecutive(a, b):
    return a is not None and b.frame == a.frame + 1 and not (a.flags & SKIP) and not (b.flags & SKIP)


def selected(path):
    """Yield (kind, prev, rec) for the session starts, respawns and the first
    rider record, streaming the file."""
    _, recs = snapshot.read(path)
    prev = None          # record k-1
    cur = None           # record k
    after_gap = False    # the current clock-0 run follows a no-rider record
    run_ok = False
    first_seen = False
    for k, r in enumerate(recs):
        nxt = Rec(k, r)
        if cur is not None:
            if cur.live():
                if not first_seen:
                    first_seen = True
                    yield "first", prev, cur
                clock = cur.w(W_CLOCK, "<f")
                if clock == 0.0:
                    run_ok = run_ok or after_gap
                    nclock = nxt.w(W_CLOCK, "<f") if nxt.live() else None
                    if run_ok and nxt.frame == cur.frame + 1 and nclock is not None and nclock > 0.0:
                        yield "start", prev, cur
                        run_ok = False
                else:
                    run_ok = False
                after_gap = False
                if prev is not None and prev.live() and consecutive(prev, cur) \
                        and prev.state() == 0x54 and cur.state() == 4:
                    yield "respawn", prev, cur
            else:
                after_gap = True
                run_ok = False
        prev, cur = cur, nxt


# ---------------------------------------------------------------------------
# The comparison

SELECTION = {"start": set(), "respawn": {("player", 0x2c)}, "first": {("player", 0x2c)}}


def compare(kind, prev, rec, terms, tally):
    """Compare a record with the account. Returns the failing independent
    fields and the recording-derived fields that differ."""
    bad, soft = [], []
    branch = "start" if kind == "start" else "respawn"
    for f in FIELDS:
        key = (f.region, f.off)
        buf = rec.P if f.region == "player" else rec.B
        got = read(buf, f.off, f.width)
        want = f.fresh if branch == "start" or f.respawn is None else f.respawn
        if callable(want):
            if prev is None or prev.state() != 0x54:
                continue
            want = want(prev.P)
        t = tally.setdefault((kind, key), [0, 0, 0.0])
        if key in SELECTION[kind]:
            continue
        if f.kind in ("POS", "AXIS"):
            if terms is None:
                continue
            want = terms[key]
            err = abs(got - want)
            ok = err <= (POS_TOL if f.kind == "POS" else AXIS_TOL)
            hard = True
        elif f.kind == "STEP":
            if want is None:
                continue
            err = abs(got - want)
            ok = err <= f.tol
            hard = branch == "start"
        else:
            err = 0.0
            ok = as_bits(got, f.width) == as_bits(want, f.width)
            hard = f.kind == "EXACT"
        t[0] += 1; t[1] += ok; t[2] = max(t[2], err)
        if not ok and hard:
            (bad if f.label in INDEPENDENT else soft).append("%s+%#x got %r want %r" % (f.region, f.off, got, want))
    return bad, soft


def main(argv):
    verbose = "--verbose" in argv
    shipped = exe = None
    names = []
    it = iter(a for a in argv if a != "--verbose")
    for a in it:
        if a == "--shipped":
            shipped = next(it)
        elif a == "--example":
            exe = next(it)
        else:
            names.append(a)
    paths = []
    for n in names or DEFAULT_FILES:
        p = n if os.path.exists(n) else os.path.join(SNAPS, n + ".snap")
        if os.path.exists(p):
            paths.append(p)
        else:
            dataroot.skip("%s not found" % p)
    beaches = {header(p).get("beach", "").upper() for p in paths}
    terms = shipped_terms(shipped, exe, beaches)
    if terms is None:
        print("no shipped terms: build tools/compare/checks/session/build.sh, or pass --shipped/--example")
        return 2
    tally = {}
    count = {k: [0, 0, 0] for k in ("start", "respawn", "first")}   # records, independent ok, consistent
    slots_at_start = []
    flip_mismatch = 0
    for p in paths:
        name = os.path.splitext(os.path.basename(p))[0]
        beach = header(p).get("beach", "").upper()
        n = {"start": 0, "respawn": 0}
        for kind, prev, rec in selected(p):
            slot = rec.w(W_SLOT)
            d = terms.get((beach, slot))
            if d is not None and rec.w(W_FLIP) is not None and (rec.w(W_FLIP) & 0xff != 0) != d["flag"]:
                flip_mismatch += 1
                print("  flip flag 0 at %s frame %d (the wave start sets it later)" % (kind, rec.frame))
            if kind == "first":
                st = rec.state()
                print("%s (%s): first rider record frame %d, state %#x, rw_wave %s"
                      % (name, beach, rec.frame, st, slot))
                if st != 4:
                    continue
            bad, soft = compare(kind, prev, rec, want_terms(d) if d else None, tally)
            c = count[kind]
            c[0] += 1; c[1] += not bad; c[2] += not soft
            if kind in n:
                n[kind] += 1
            if kind == "start":
                slots_at_start.append(slot)
                print("  session start: frame %d, rw_wave %s, beach %s" % (rec.frame, slot, beach))
            if verbose or bad or (kind == "start" and soft):
                print("  %s frame %d: %s%s" % (kind, rec.frame, "; ".join(bad) or "independent fields ok",
                                               ("; recording-derived differ: " + "; ".join(soft)) if soft else ""))
        print("  %s: %d session starts, %d respawns" % (name, n["start"], n["respawn"]))
    print()
    print("%-7s %-6s %-5s %-8s %-9s %12s %12s %12s  %s" % ("region", "offset", "width", "kind", "label",
                                                          "start", "respawn", "first(st 4)", "max err s/r"))
    for f in FIELDS:
        key = (f.region, f.off)
        cells = []
        for kind in ("start", "respawn", "first"):
            if key in SELECTION[kind]:
                cells.append("selection")
            else:
                t = tally.get((kind, key), [0, 0, 0.0])
                cells.append("%d/%d" % (t[1], t[0]))
        es = tally.get(("start", key), [0, 0, 0.0])[2]; er = tally.get(("respawn", key), [0, 0, 0.0])[2]
        print("%-7s %#06x %-5s %-8s %-9s %12s %12s %12s  %.2g / %.2g" % (
            f.region, f.off, f.width, f.kind, f.label, cells[0], cells[1], cells[2], es, er))
    print()
    s, r, fr = count["start"], count["respawn"], count["first"]
    print("distinct session starts: %d (rw_wave at the start: %s)" % (s[0], sorted(set(slots_at_start))))
    print("session starts: independent fields (BINARY/SHIPPED) match in %d/%d; "
          "recording-derived fields (MEASURED/FITTED) agree in %d/%d" % (s[1], s[0], s[2], s[0]))
    print("respawns: independent fields match in %d/%d records (0x2c is the selection); "
          "recording-derived agree in %d/%d" % (r[1], r[0], r[2], r[0]))
    print("first rider records in state 4: independent fields match in %d/%d" % (fr[1], fr[0]))
    print("flip flag (wave word 12) differs from BEACHDATA's break flag in %d records" % flip_mismatch)
    ok = s[1] == s[0] and r[1] == r[0] and s[0] > 0 and all(x == 0 for x in slots_at_start)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
