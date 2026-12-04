#!/usr/bin/env python3
"""census.py on a hand-built snapshot (python3 tools/compare/test_census.py)."""
import os
import struct
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import census    # noqa: E402
import snapshot  # noqa: E402

HEADER = {"pe_timestamp": 0x3F40DA1B, "beach": "SEBASTIAN", "fixed_step": True,
          "regions": [{"name": "player", "size": 0x2000}], "notes": "test"}


def player(state, zone=6, airborne=0):
    b = bytearray(0x2000)
    struct.pack_into("<I", b, 0x2C, state)
    struct.pack_into("<I", b, 0xDB4, zone)
    b[0x454] = airborne
    return bytes(b)


def write(path, rows, header=HEADER):
    """rows: (frame, state, buttons, stick_x, stick_y, flags)."""
    w = snapshot.Writer(path, header)
    for frame, state, buttons, sx, sy, flags in rows:
        w.write(frame, frame / 60.0, 1 / 60.0, flags, sx, sy, buttons,
                None if flags & snapshot.NO_RIDER else [player(state)])
    w.close()


F = 1  # buttons bit 0


class CensusTest(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp()

    def path(self, name):
        return os.path.join(self.dir, name)

    def test_brief_example(self):
        p = self.path("a.snap")
        # states 4a,4a,1c,1c,4a; F down on the third frame
        write(p, [(100, 0x4A, 0, 0, 0, 0), (101, 0x4A, 0, 0, 0, 0), (102, 0x1C, F, 0, 0, 0),
                  (103, 0x1C, 0, 0, 0, 0), (104, 0x4A, 0, 0, 0, 0)])
        c = census.Census()
        c.add(p)
        self.assertEqual(c.transitions[(0x4A, 0x1C)].count, 1)
        self.assertEqual(dict(c.transitions[(0x4A, 0x1C)].keys), {"F": 1})
        self.assertEqual(c.transitions[(0x1C, 0x4A)].count, 1)
        self.assertEqual(dict(c.transitions[(0x1C, 0x4A)].keys), {"-": 1})
        self.assertEqual(len(c.transitions), 2)
        self.assertEqual(c.states[0x1C].dwells, [2])
        self.assertEqual(c.states[0x1C].frames, 2)
        self.assertEqual(c.states[0x4A].frames, 3)
        self.assertEqual(c.states[0x1C].beaches, {"SEBASTIAN"})
        # the F press is seen to cause 1c from 4a
        self.assertEqual(c.key_effects["F"][(0x4A, 0x1C)], 1)
        md = census.render(c)
        self.assertIn("| `4a` → `1c` | 1 | F |", md)

    def test_gaps_written_and_paused_break_transitions(self):
        p = self.path("b.snap")
        write(p, [(10, 0x4A, 0, 0, 0, 0), (12, 0x1C, 0, 0, 0, 0),           # gap
                  (13, 0x3D, 0, 0, 0, snapshot.WRITTEN),                    # placed
                  (14, 0x3D, 0, 0, 0, snapshot.PAUSED),                     # paused
                  (15, 0x32, 0, 0, 0, 0),
                  (16, 0, 0, 0, 0, snapshot.NO_RIDER), (17, 0x32, 0, 0, 0, 0)])
        c = census.Census()
        c.add(p)
        self.assertEqual(len(c.transitions), 0)
        self.assertEqual(c.states[0x32].frames, 2)
        # dwell counts only runs entered and left by a transition
        self.assertEqual(c.states[0x32].dwells, [])
        self.assertEqual(c.states[0x32].entries, 0)

    def test_demo_pause_bit_does_not_stop_a_demo(self):
        p = self.path("d.snap")
        dp = snapshot.DEMO | snapshot.PAUSED
        write(p, [(1, 0x4A, 0, 0, 0, dp), (2, 0x1C, 0, 0, 0, dp), (3, 0x1C, 0, 0, 0, dp)])
        c = census.Census()
        c.add(p)
        self.assertEqual(dict(c.transitions[(0x4A, 0x1C)].keys), {"demo": 1})
        self.assertEqual(c.states[0x1C].frames, 2)

    def test_press_cut_short_by_a_write_counts_as_no_change(self):
        p = self.path("e.snap")
        write(p, [(1, 0x4A, 0, 0, 0, 0), (2, 0x4A, F, 0, 0, 0), (3, 0x4A, F, 0, 0, 0),
                  (4, 0x4A, 0, 0, 0, snapshot.WRITTEN), (5, 0x4A, F, 0, 0, 0)])
        c = census.Census()
        c.add(p)
        # one press cut by the write, one by the file end
        self.assertEqual(c.key_effects["F"][(0x4A, None)], 2)

    def test_stick_keys_named(self):
        p = self.path("c.snap")
        write(p, [(1, 0x4A, 0, 0, 0, 0), (2, 0x1C, 0, -1.0, 0, 0), (3, 0x3D, 0, 1.0, 1.0, 0)])
        c = census.Census()
        c.add(p)
        self.assertEqual(dict(c.transitions[(0x4A, 0x1C)].keys), {"Left": 1})
        self.assertEqual(dict(c.transitions[(0x1C, 0x3D)].keys), {"Right+Down": 1})


if __name__ == "__main__":
    unittest.main()
