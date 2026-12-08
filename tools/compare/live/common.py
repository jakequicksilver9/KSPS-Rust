"""Shared helpers for the plan-6 live drivers (run in WSL, lease held).

Field offsets (player region): state +0x2c, base_state +0x30, mode +0x34,
zone +0xdb4, airborne byte +0x454; motion object M = P+0x36c: thrust M+0x18
(P+0x384), lean_max_deg M+0xdc (P+0x448), turn_scale M+0xe0 (P+0x44c), lean
M+0x9b4 (P+0xd20), maneuver M+0xa68 (P+0xdd4), turn_rate M+0xa6c (P+0xdd8).
"""
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))

import coverage_real  # noqa: E402
import snapshot  # noqa: E402
import tap_real  # noqa: E402

CAPTURES = "/mnt/c/Projs/KSPS/captures/compare"

OFF = {"state": (0x2C, "I"), "base": (0x30, "I"), "mode": (0x34, "I"), "zone": (0xDB4, "I"),
       "thrust": (0x384, "f"), "lean_max": (0x448, "f"), "turn_scale": (0x44C, "f"),
       "lean": (0xD20, "f"), "maneuver": (0xDD4, "I"), "turn_rate": (0xDD8, "f")}


def fld(s, name):
    reg = coverage_real.regions_of(s.regions if hasattr(s, "regions") else s)
    o, t = OFF[name]
    return struct.unpack_from("<" + t, reg["player"], o)[0]


def airborne(s):
    reg = coverage_real.regions_of(s.regions if hasattr(s, "regions") else s)
    return reg["player"][tap_real.P_AIRBORNE]


def pos(s):
    return coverage_real.node_pos(s.regions)


def speed(s):
    return coverage_real.motion(s.regions)[1]


def yaw(s):
    return coverage_real.yaw(s.regions)


def desc(s):
    if s.regions is None:
        return "frame %d no rider flags %x" % (s.frame, s.flags)
    x, y, z = pos(s)
    return ("frame %d st %#x mode %d zone %#x air %d pos %.2f %.2f %.2f v %.2f yaw %.2f"
            % (s.frame, fld(s, "state"), fld(s, "mode"), fld(s, "zone"), airborne(s),
               x, y, z, speed(s), yaw(s)))


class Live:
    """Rig + optional recorder; every record() writes the current stop."""

    def __init__(self, path=None, notes=""):
        self.rig = coverage_real.Rig()
        self.beach = tap_real.beach_name(self.rig.p)
        self.rec = None
        self.written = True
        if path:
            if os.path.exists(path):
                raise SystemExit("refusing to overwrite %s" % path)
            self.rec = coverage_real.Recorder(path, self.beach, coverage_real.H_NOTE + notes)
        self.s = self.rig.unpause()

    def step(self, keys=None, record=False):
        """Hold `keys`, step one frame, return the new stop (recorded if asked)."""
        if keys is not None:
            self.rig.keys(keys)
        if self.rig.unidle(self.s):
            self.written = True
        self.rig.step()
        self.s = self.rig.stop()
        if self.s.flags & snapshot.PAUSED:
            self.s = self.rig.unpause()
            self.written = True
        if record:
            self.record()
        return self.s

    def record(self, s=None):
        s = s or self.s
        self.rec.write(s, written=self.written)
        self.rec.w.flush()
        self.written = False

    def write(self, addr, data):
        self.rig.g.write(addr, data)
        self.written = True

    def close(self):
        try:
            self.rig.keys([])
        except Exception:
            pass
        if self.rec:
            self.rec.close()
        self.rig.close()
