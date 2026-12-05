"""Build the first rider frame from the account (account.py, SESSION_START.md)
and compare it, field by field, with the recordings.

Records compared:
- session starts: a record in state 5 with base_state 5, mode 4, momentum
  exactly 0 and the body's step 0 (nullrider.snap frame 4608 is the one
  recorded fresh session start);
- each file's first rider record if it is a respawn or a session start;
- every respawn record (state 0x54 -> 4, consecutive frames).

EXACT fields must match bit for bit. POS and AXIS are computed from the
record's wave (wave2 markers, WAVEDATA, grid box) and the beach row; a file
without wave2 borrows them from a file of the same beach. STEP fields are
compared within their tolerance at a session start and only reported at a
respawn (the record already holds the frame's board update, TAKEOFF.md 3.5).
LEFTOVER fields are reported, never failed.

Usage: python check_session.py [files...] [--cache DIR] [--verbose]
Exit status 1 if an EXACT, POS or AXIS field (or a STEP field at a session
start) is off.
"""
import os
import struct
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))   # tools/compare/checks
sys.path.insert(0, HERE)
import limits_model as lm  # noqa: E402
from account import FIELDS  # noqa: E402

DEFAULT_FILES = ["nullrider", "query_sebastian_1", "query_sebastian_long_1", "query_trestles_1",
                 "query_wavehouse_1", "query_wavehouse_2", "takeoff_sebastian_1", "takeoff_sebastian_2",
                 "takeoff_trestles_1", "takeoff_wavehouse_1"]
UP = np.array([0.0, 1.0, 0.0])
POS_TOL = 1e-4
AXIS_TOL = 1e-5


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


def axis(rec, k, breaks):
    """FUN_004ae080: M+0xa94 (P+0xe00) and M+0xaa0 (P+0xe0c..0xe14)."""
    d = rec.marker(0x1d, k) - rec.marker(0x17, k)
    d = d - np.dot(d, UP) * UP
    a = d / np.linalg.norm(d)
    c = np.cross(a, UP)
    c = -c if breaks else c
    return a, c


def has_wave(rec, k):
    return bool(np.any(rec.W2[k, 0x60:0x60 + 0x740]))


def wave_terms(rec, k, beach):
    p = lm.respawn_point(rec, k, beach)
    a, c = axis(rec, k, beach["breaks"])
    return {("body", 0x20): p[0], ("body", 0x28): p[2], ("player", 0xe00): a[0], ("player", 0xe14): c[2]}


def is_start(rec, k):
    b = rec.B[k].tobytes()
    mom = struct.unpack_from("<3f", b, 0x6c)
    return (rec.st[k] == 5 and rec.u(0x30)[k] == 5 and rec.md[k] == 4
            and all(m == 0.0 for m in mom) and struct.unpack_from("<f", b, 0x80)[0] == 0.0)


def is_respawn(rec, k):
    return k > 0 and rec.st[k - 1] == 0x54 and rec.st[k] == 4 and rec.frame_ok(k - 1)


def compare(rec, k, kind, terms, tally, verbose, name):
    """Compare record k with the account; kind is 'start' or 'respawn'."""
    P = rec.P[k].tobytes(); Bd = rec.B[k].tobytes()
    bad = []
    for f in FIELDS:
        buf = P if f.region == "player" else Bd
        got = read(buf, f.off, f.width)
        want = f.fresh if kind == "start" or f.respawn is None else f.respawn
        if callable(want):
            if k == 0 or rec.st[k - 1] != 0x54:
                continue
            want = want(rec.P[k - 1].tobytes())
        key = (f.region, f.off)
        t = tally.setdefault(key, {"start": [0, 0], "respawn": [0, 0], "err": {"start": 0.0, "respawn": 0.0}})
        if f.kind in ("POS", "AXIS"):
            if terms is None:
                continue
            want = terms[key]
            err = abs(got - want)
            ok = err <= (POS_TOL if f.kind == "POS" else AXIS_TOL)
            t["err"][kind] = max(t["err"][kind], err)
            hard = True
        elif f.kind == "STEP":
            if want is None:
                continue
            err = abs(got - want)
            t["err"][kind] = max(t["err"][kind], err)
            ok = err <= f.tol
            hard = kind == "start"
        else:
            ok = as_bits(got, f.width) == as_bits(want, f.width) if want is not None else True
            hard = f.kind == "EXACT"
        t[kind][0] += 1; t[kind][1] += ok
        if not ok and hard:
            bad.append("%s+%#x got %r want %r" % (f.region, f.off, got, want))
    if verbose or bad:
        print("  %s %s record %d frame %d: %s" % (name, kind, k, rec.H[k, 0], "; ".join(bad) if bad else "ok"))
    return not bad


def main(argv):
    verbose = "--verbose" in argv
    argv = [a for a in argv if a != "--verbose"]
    names = [a for i, a in enumerate(argv) if a != "--cache" and (i == 0 or argv[i - 1] != "--cache")]
    if not names:
        argv = argv + DEFAULT_FILES
    recs = lm.recordings(argv)
    # Per-beach wave terms from the first record with wave2, for files without.
    borrowed = {}
    for name, rec in recs:
        beach = lm.beach_constants(rec.beach)
        for k in range(len(rec.st)):
            if is_respawn(rec, k) and has_wave(rec, k):
                borrowed.setdefault(rec.beach, (name, wave_terms(rec, k, beach)))
                break
    tally = {}
    n = {"start": [0, 0], "respawn": [0, 0]}
    for name, rec in recs:
        beach = lm.beach_constants(rec.beach)
        fl = rec.H[:, 3].astype(int)
        live = [k for k in range(len(rec.st)) if not fl[k] & lm.snapshot.NO_RIDER]
        if not live:
            continue
        first = live[0]
        starts = [k for k in live if is_start(rec, k)]
        resp = [k for k in live if is_respawn(rec, k)]
        # A file that opens in state 4 opens on a respawn record (its 0x54
        # record is not in the file): compare it as one.
        if rec.st[first] == 4 and first not in resp and rec.u(0x30)[first] == 4 and rec.h16(0x210)[first] == 0x144:
            resp.insert(0, first)
        print("%s (%s): first rider record %d frame %d state %#x; session starts %d, respawns %d"
              % (name, rec.beach, first, rec.H[first, 0], rec.st[first], len(starts), len(resp)))
        for kind, ks in (("start", starts), ("respawn", resp)):
            for k in ks:
                if has_wave(rec, k):
                    terms = wave_terms(rec, k, beach)
                elif rec.beach in borrowed:
                    terms = borrowed[rec.beach][1]
                    if verbose or kind == "start":
                        print("  (wave terms from %s)" % borrowed[rec.beach][0])
                else:
                    terms = None
                n[kind][0] += 1
                n[kind][1] += compare(rec, k, kind, terms, tally, verbose, name)
    print()
    print("%-7s %-6s %-5s %-8s %-9s %15s %15s  %s" % ("region", "offset", "width", "kind", "label",
                                                      "start ok/n", "respawn ok/n", "max err start / respawn"))
    for f in FIELDS:
        t = tally.get((f.region, f.off))
        if t is None:
            continue
        print("%-7s %#06x %-5s %-8s %-9s %15s %15s  %.2g / %.2g" % (
            f.region, f.off, f.width, f.kind, f.label, "%d/%d" % (t["start"][1], t["start"][0]),
            "%d/%d" % (t["respawn"][1], t["respawn"][0]), t["err"]["start"], t["err"]["respawn"]))
    print()
    print("session starts: %d/%d records match; respawns: %d/%d records match (EXACT, POS, AXIS)"
          % (n["start"][1], n["start"][0], n["respawn"][1], n["respawn"][0]))
    return 0 if n["start"][1] == n["start"][0] and n["respawn"][1] == n["respawn"][0] else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
