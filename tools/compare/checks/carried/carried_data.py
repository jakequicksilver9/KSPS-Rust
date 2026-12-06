"""Light loader for the CARRIED.md checks: one pass over a .snap, keeping only
the words the checks read (a few hundred bytes per record, not the 36 KB
record). Recordings are read in place (dataroot); nothing is written next to
them. Offsets are into the player P, the body B and the timers region
(SNAPSHOT.md, FIELD_MAP.md)."""
import os
import struct
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(os.path.dirname(HERE)))  # tools/compare
import dataroot  # noqa: E402
import snapshot  # noqa: E402

SKIP = snapshot.NO_RIDER | snapshot.PAUSED | snapshot.WRITTEN

# (name, region, offset, numpy type, count)
FIELDS = [
    ("state", "player", 0x2C, "<u4", 1),
    ("base", "player", 0x30, "<u4", 1),
    ("mode", "player", 0x34, "<u4", 1),
    ("clip", "player", 0x210, "<i2", 1),
    ("clip2", "player", 0x216, "<u2", 1),
    ("alt", "player", 0x190C, "<u4", 1),
    ("airborne", "player", 0x454, "u1", 1),
    ("normal", "player", 0xD60, "<f4", 3),      # main query normal
    ("water", "player", 0xD54, "<f4", 3),       # main query water velocity
    ("solved", "player", 0xCFC, "<f4", 3),      # main query solved point
    ("sm", "player", 0xD14, "<u4", 1),          # steer_mode
    ("wiped", "player", 0xD74, "u1", 1),
    ("p1838", "player", 0x1838, "<f4", 3),      # the settle's last target up
    ("e1818", "player", 0x1818, "<u4", 1),      # trick_event_last
    ("e1824", "player", 0x1824, "u1", 1),       # trick_event_new
    ("e1828", "player", 0x1828, "u1", 1),
    ("done", "player", 0x1844, "u1", 1),
    ("sclock", "player", 0x1960, "<f4", 1),
    ("stime", "player", 0x1964, "<f4", 1),
    ("rows", "body", 0x2C, "<f4", 12),          # 3 rows of 4 floats
    ("node2", "node2", 0x0, "<f4", 16),         # board node world matrix
    ("lean", "player", 0xD20, "<f4", 1),
    ("pos", "body", 0x20, "<f4", 3),
    ("mom", "body", 0x6C, "<f4", 3),
    ("mass", "body", 0x0, "<f4", 1),
]
TIMER_FIELDS = [("t_ptr", 4, "<u4"), ("t_time", 8 + 0x48, "<f4"), ("t_end", 8 + 0x50, "<f4"),
                ("t_blend", 8 + 0x58, "<f4"), ("t_elapsed", 8 + 0x5C, "<f4"),
                ("t_flags", 8 + 0x60, "<u4")]


class Rec:
    pass


def load(stem, cache=None):
    """Rec with arrays: hdr (frame, clock, dt, flags, sx, sy, buttons) and one
    array per FIELDS / TIMER_FIELDS entry. None when the file is missing.
    cache: a directory for an .npz of the extracted words (never next to the
    recordings)."""
    path = stem if os.path.exists(stem) else os.path.join(dataroot.snap_dir(), stem + ".snap")
    if not os.path.exists(path):
        dataroot.skip("%s not found" % path)
        return None
    name = os.path.splitext(os.path.basename(path))[0]
    cpath = os.path.join(cache, "carried_" + name + ".npz") if cache else None
    if cpath and os.path.exists(cpath) and os.path.getmtime(cpath) > os.path.getmtime(path):
        d = np.load(cpath, allow_pickle=False)
        out = Rec()
        out.name = name
        out.beach = str(d["beach"])
        out.has_timers = bool(d["has_timers"])
        for k in d.files:
            if k not in ("beach", "has_timers"):
                setattr(out, k, d[k])
        out.R = out.rows.reshape(-1, 3, 4)[:, :, :3].astype(np.float64)
        return out
    header, recs = snapshot.read(path)
    names = [r["name"] for r in header["regions"]]
    has_t = "timers" in names
    hdr = []
    cols = {f[0]: [] for f in FIELDS}
    tcols = {f[0]: [] for f in TIMER_FIELDS}
    for r in recs:
        hdr.append((r.frame, r.clock, r.dt, r.flags, r.stick_x, r.stick_y, r.buttons))
        g = r.regions
        for name, reg, off, ty, n in FIELDS:
            if g:
                a = np.frombuffer(g[reg], dtype=ty, count=n, offset=off)
            else:
                a = np.zeros(n, dtype=ty)
            cols[name].append(a if n > 1 else a[0])
        for name, off, ty in TIMER_FIELDS:
            if g and has_t:
                tcols[name].append(np.frombuffer(g["timers"], dtype=ty, count=1, offset=off)[0])
            else:
                tcols[name].append(0)
    out = Rec()
    out.name = os.path.splitext(os.path.basename(path))[0]
    out.beach = header.get("beach", "")
    out.hdr = np.array(hdr, dtype=np.float64)
    out.has_timers = has_t
    for k, v in cols.items():
        setattr(out, k, np.array(v))
    for k, v in tcols.items():
        setattr(out, k, np.array(v))
    out.R = out.rows.reshape(-1, 3, 4)[:, :, :3].astype(np.float64)
    if cpath:
        os.makedirs(cache, exist_ok=True)
        arrs = {k: getattr(out, k) for k in ["hdr"] + [f[0] for f in FIELDS] + [f[0] for f in TIMER_FIELDS]}
        np.savez(cpath, beach=np.array(out.beach), has_timers=np.array(has_t), **arrs)
    return out


def pair_ok(rec, k):
    """k -> k+1 is one ordinary step: consecutive frames, both records live."""
    fl = rec.hdr[:, 3].astype(int)
    return (k + 1 < len(rec.hdr) and not (fl[k] & SKIP) and not (fl[k + 1] & SKIP)
            and rec.hdr[k + 1, 0] == rec.hdr[k, 0] + 1)


def exe_f32(va):
    """The f32 at virtual address va in kspsOLD.exe."""
    sys.path.insert(0, os.path.dirname(HERE))
    import limits_model as lm
    return struct.unpack("<f", lm.exe_bytes(va, 4))[0]
