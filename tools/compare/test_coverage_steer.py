#!/usr/bin/env python3
"""coverage_real.random_steer: the fixed-pause take-off plan (--paddle-frames)."""
import os
import random
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import coverage_real as cr  # noqa: E402


class PaddleFramesTest(unittest.TestCase):
    def test_state4_waits_one_frame(self):
        self.assertEqual(cr.random_steer(random.Random(1), 4, paddle_frames=90), [[]])

    def test_prone_paddles_exactly_then_f(self):
        for st in (5, 6):
            plan = cr.random_steer(random.Random(1), st, paddle_frames=90)
            self.assertEqual(plan, [["Up"]] * 90 + [["f"]] * 12)

    def test_default_unchanged(self):
        a = cr.random_steer(random.Random(3), 5)
        b = cr.random_steer(random.Random(3), 5, paddle=True, paddle_frames=None)
        self.assertEqual(a, b)
        self.assertIn(len(a) - 12, (0, 60, 120, 180))

    def test_riding_ignores_paddle_frames(self):
        a = cr.random_steer(random.Random(5), 0x4A)
        b = cr.random_steer(random.Random(5), 0x4A, paddle_frames=90)
        self.assertEqual(a, b)


if __name__ == "__main__":
    unittest.main()
