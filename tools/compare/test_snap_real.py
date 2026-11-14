"""Offline tests of snap_real's checks on synthetic records (no game needed).

    python3 -m unittest test_snap_real      # in tools/compare, inside WSL
"""
import os
import struct
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import snap_real  # noqa: E402
import snapshot   # noqa: E402

HEADER = {"pe_timestamp": 0x3F40DA1B, "beach": "TEST", "fixed_step": True,
          "regions": [{"name": n, "size": s} for n, s in snap_real.REGIONS], "notes": ""}
DT = 1.0 / 60
VEL = (3.0, 0.0, -1.5)
MASS = 2.0


def f32(x):
    return struct.unpack("<f", struct.pack("<f", x))[0]


def truth(frame):
    """Position and state of the synthetic rider at a frame: steady motion."""
    return tuple(f32(10.0 + v * DT * frame) for v in VEL), 4 + frame % 3


def rec(frame, at=None):
    """The record taken at `frame`; its node/player bytes are those of frame `at`."""
    pos, state = truth(frame if at is None else at)
    player = bytearray(0x2000)
    struct.pack_into("<I", player, 0x2C, state)
    node = bytearray(0x40)
    struct.pack_into("<3f", node, 0x30, *pos)
    body = bytearray(0x100)
    struct.pack_into("<f", body, 0, MASS)
    struct.pack_into("<3f", body, 0x6C, *(v * MASS for v in VEL))
    regions = {"player": bytes(player), "node": bytes(node), "node2": bytes(0x40),
               "body": bytes(body), "wave": bytes(52), "view": bytes(0x80)}
    return snapshot.Record(frame, frame * DT, f32(DT), 0, 0.0, 0.0, 0, regions)


def run(recs, tap):
    return {what.split(" (")[0]: (ok, of) for what, ok, of in snap_real.check(HEADER, recs, tap)}


class CheckTest(unittest.TestCase):
    def setUp(self):
        self.tap = {f: truth(f) for f in range(100, 110)}

    def test_consistent_recording_passes(self):
        res = run([rec(f) for f in range(100, 110)], self.tap)
        for what, (ok, of) in res.items():
            self.assertEqual(ok, of, what)

    def test_region_one_frame_stale_fails_position_and_state(self):
        recs = [rec(f) for f in range(100, 110)]
        recs[5] = rec(105, at=104)
        res = run(recs, self.tap)
        self.assertEqual(res["node+0x30 position == tap_real's at the same stop"], (9, 10))
        self.assertEqual(res["player[0x2c] == tap_real's state at the same stop"], (9, 10))

    def test_whole_recording_shifted_by_a_stop_fails_everywhere(self):
        res = run([rec(f, at=f + 1) for f in range(100, 110)], self.tap)
        self.assertEqual(res["node+0x30 position == tap_real's at the same stop"], (0, 10))

    def test_other_player_slot_fails(self):
        other = {f: ((0.0, 0.0, 0.0), 99) for f in range(100, 110)}
        res = run([rec(f) for f in range(100, 110)], other)
        self.assertEqual(res["node+0x30 position == tap_real's at the same stop"], (0, 10))
        self.assertEqual(res["player[0x2c] == tap_real's state at the same stop"], (0, 10))

    def test_gap_and_short_region_fail(self):
        recs = [rec(f) for f in range(100, 110) if f != 104]
        r = recs[0]
        recs[0] = r._replace(regions=dict(r.regions, body=bytes(0x80)))
        res = run(recs, self.tap)
        self.assertEqual(res["frames strictly consecutive"], (7, 8))
        self.assertEqual(res["rider records carry all six regions at their sizes"], (8, 9))

    def test_motion_residuals_zero_for_steady_motion(self):
        before, after, ratio = snap_real.motion_residuals([rec(f) for f in range(100, 110)])
        self.assertEqual(len(before), 9)
        self.assertLess(max(before + after), 1e-4)
        for x in ratio:
            self.assertAlmostEqual(x, 1.0, places=3)

    def test_motion_residuals_show_a_stale_position(self):
        recs = [rec(f) for f in range(100, 110)]
        recs[5] = rec(105, at=104)
        before, _, _ = snap_real.motion_residuals(recs)
        step = DT * (VEL[0] ** 2 + VEL[2] ** 2) ** 0.5
        self.assertAlmostEqual(max(before), step, places=4)

    def test_motion_skips_flagged_pairs(self):
        recs = [rec(f) for f in range(100, 103)]
        recs[1] = recs[1]._replace(flags=snapshot.WRITTEN)
        self.assertEqual(snap_real.motion_residuals(recs), ([], [], []))


class DetachTest(unittest.TestCase):
    def test_detach_of_a_dead_game_does_not_raise(self):
        for exc in (IndexError("index out of range"), OSError("short read"),
                    snap_real.gamectl.GameGone("gone")):
            class Dead:
                def detach(self, exc=exc):
                    raise exc
            snap_real.safe_detach(Dead())


if __name__ == "__main__":
    unittest.main()
