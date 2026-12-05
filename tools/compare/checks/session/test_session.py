"""Tests for the session-start account (SESSION_START.md).

    cd tools/compare/checks/session && python3 -m unittest test_session

The axis and recording tests need numpy; the recording test also needs
captures/compare/snap/nullrider.snap (recordings are not committed).
"""
import io
import os
import sys
import unittest
from contextlib import redirect_stdout

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import account  # noqa: E402

try:  # the checker needs numpy (limits_model); the account does not
    import numpy as np
    import check_session as cs
except ImportError:
    np = cs = None
HAVE_SNAP = cs is not None and os.path.exists(os.path.join(cs.lm.SNAPS, "nullrider.snap"))

WIDTH = {"f32": 4, "u32": 4, "u16": 2, "u8": 1}


class AccountTest(unittest.TestCase):
    def test_fields_in_range_and_unique(self):
        seen = set()
        for f in account.FIELDS:
            size = 0x1a54 if f.region == "player" else 0xc0
            self.assertIn(f.width, WIDTH)
            self.assertLessEqual(f.off + WIDTH[f.width], size, f)
            self.assertNotIn((f.region, f.off), seen, f)
            seen.add((f.region, f.off))
            self.assertIn(f.kind, ("EXACT", "POS", "AXIS", "STEP", "LEFTOVER"), f)
            self.assertIn(f.label, ("BINARY", "SHIPPED", "FITTED", "MEASURED"), f)
            self.assertTrue(f.source, f)

    def test_every_fitted_value_is_labelled(self):
        for f in account.FIELDS:
            if f.kind == "LEFTOVER" and "no writer" in f.source:
                self.assertEqual(f.label, "FITTED", f)

    def test_state_words(self):
        by = {(f.region, f.off): f for f in account.FIELDS}
        self.assertEqual((by["player", 0x2c].fresh, by["player", 0x2c].respawn), (5, 4))
        self.assertEqual(by["player", 0x34].fresh, 4)
        self.assertEqual((by["player", 0x210].fresh, by["player", 0x210].respawn), (0xff, 0x144))
        rule = by["player", 0x18e4].respawn
        self.assertEqual(rule(bytes(0x1a54)), 1)
        self.assertEqual(rule(bytes(0x1001) + b"\x01" + bytes(0x1a54 - 0x1002)), 0)


@unittest.skipIf(cs is None, "numpy not installed")
class AxisTest(unittest.TestCase):
    class FakeRec:
        def __init__(self, m17, m1d):
            self.m = {0x17: np.array(m17, float), 0x1d: np.array(m1d, float)}

        def marker(self, i, k):
            return self.m[i]

    def test_axis_drops_up_part_and_sign(self):
        rec = self.FakeRec([10.0, 3.0, 0.0], [0.0, -2.0, 0.0])
        a, c = cs.axis(rec, 0, breaks=False)
        np.testing.assert_allclose(a, [-1.0, 0.0, 0.0])
        np.testing.assert_allclose(c, [0.0, 0.0, -1.0])
        _, c2 = cs.axis(rec, 0, breaks=True)
        np.testing.assert_allclose(c2, -c)


@unittest.skipUnless(HAVE_SNAP, "numpy or nullrider.snap not present")
class RecordingTest(unittest.TestCase):
    def test_nullrider_session_start(self):
        argv = ["nullrider"]
        if os.path.exists(os.path.join(cs.lm.SNAPS, "takeoff_sebastian_1.snap")):
            argv.append("takeoff_sebastian_1")
        out = io.StringIO()
        with redirect_stdout(out):
            status = cs.main(argv)
        text = out.getvalue()
        self.assertEqual(status, 0, text)
        self.assertIn("session starts: 4/4 records match", text)


if __name__ == "__main__":
    unittest.main()
