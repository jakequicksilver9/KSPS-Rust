"""Tests for the session-start account (SESSION_START.md).

    cd tools/compare/checks/session && python3 -m unittest test_session

The recording test needs captures/compare/snap/nullrider.snap (recordings
are not committed) and the session_wave example (build.sh; $SESSION_WAVE).
"""
import io
import os
import re
import sys
import unittest
from contextlib import redirect_stdout

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import account  # noqa: E402

try:
    import check_session as cs
except ImportError:
    cs = None
HAVE_SNAP = (cs is not None and os.path.exists(os.path.join(cs.SNAPS, "nullrider.snap"))
             and cs.default_example() is not None)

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
        """A value labelled BINARY or SHIPPED must cite where it was read (a
        function or an address); a value with no writer before its read
        (LEFTOVER) must cite its writer or be labelled FITTED or MEASURED."""
        cite = re.compile(r"FUN_[0-9a-f]{8}|0x[0-9a-f]{6}")
        for f in account.FIELDS:
            if f.label in ("BINARY", "SHIPPED"):
                self.assertRegex(f.source, cite, f)
            if f.kind == "LEFTOVER" and not cite.search(f.source):
                self.assertIn(f.label, ("FITTED", "MEASURED"), f)

    def test_fitted_check_catches_an_unlabelled_value(self):
        bad = account.F("player", 0x16c, "u8", "LEFTOVER", 0, source="written at the take-off")
        saved = account.FIELDS
        account.FIELDS = saved + [bad]
        try:
            with self.assertRaises(AssertionError):
                self.test_every_fitted_value_is_labelled()
        finally:
            account.FIELDS = saved

    def test_state_words(self):
        by = {(f.region, f.off): f for f in account.FIELDS}
        self.assertEqual((by["player", 0x2c].fresh, by["player", 0x2c].respawn), (5, 4))
        self.assertEqual(by["player", 0x34].fresh, 4)
        self.assertEqual((by["player", 0x210].fresh, by["player", 0x210].respawn), (0xff, 0x144))
        rule = by["player", 0x18e4].respawn
        self.assertEqual(rule(bytes(0x1a54)), 1)
        self.assertEqual(rule(bytes(0x1001) + b"\x01" + bytes(0x1a54 - 0x1002)), 0)


@unittest.skipIf(cs is None, "check_session not importable")
class AxisTest(unittest.TestCase):
    def test_axis_drops_up_part_and_sign(self):
        a, c = cs.axis([10.0, 3.0, 0.0], [0.0, -2.0, 0.0], breaks=False)
        self.assertEqual(a, [-1.0, 0.0, 0.0])
        self.assertEqual(c, [0.0, 0.0, -1.0])
        _, c2 = cs.axis([10.0, 3.0, 0.0], [0.0, -2.0, 0.0], breaks=True)
        self.assertEqual(c2, [-x for x in c])


class RecordingTest(unittest.TestCase):
    def setUp(self):
        import dataroot
        if cs is None or not os.path.exists(os.path.join(cs.SNAPS, "nullrider.snap")):
            dataroot.skip("nullrider.snap not present")     # a failure under KSPS_REQUIRE_DATA=1
        if cs.default_example() is None:                    # a tool to build, not data
            self.skipTest("session_wave example not built (build.sh)")

    def test_nullrider_session_start(self):
        argv = ["nullrider"]
        if os.path.exists(os.path.join(cs.SNAPS, "takeoff_sebastian_1.snap")):
            argv.append("takeoff_sebastian_1")
        out = io.StringIO()
        with redirect_stdout(out):
            status = cs.main(argv)
        text = out.getvalue()
        self.assertEqual(status, 0, text)
        self.assertIn("distinct session starts: 1 (rw_wave at the start: [0])", text)
        self.assertIn("session starts: independent fields (BINARY/SHIPPED) match in 1/1", text)


if __name__ == "__main__":
    unittest.main()
