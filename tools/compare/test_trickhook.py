#!/usr/bin/env python3
"""trickhook against a fake /proc/<pid>/mem (no game is touched).

Needs Linux (gamectl loads libc): python3 -m unittest test_trickhook, in WSL.
"""
import os
import struct
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import gamectl      # noqa: E402
import snap_real    # noqa: E402
import trickhook as th  # noqa: E402
from test_hpin import FakeMem  # noqa: E402


def game():
    m = FakeMem()
    m.put(th.SITE1, bytes.fromhex(th.SITE1_ORIG))
    m.put(th.SITE2, bytes.fromhex(th.SITE2_ORIG))
    g = gamectl.Game()
    g.pid, g.mem, g.held = 1, m, True
    return g, m


class Layout(unittest.TestCase):
    def test_fits(self):
        self.assertLessEqual(th.CAVE1 + len(th.stub1()), th.CAVE2)
        self.assertGreaterEqual(th.CAVE1, snap_real.TAP_CAVE + len(snap_real.tap_cave()))
        self.assertLessEqual(th.CAVE2 + len(th.stub2()), 0x62E000)
        self.assertLessEqual(th.OUT + th.HOOK_SIZE, snap_real.TAP_OUT)
        self.assertEqual(len(th.site1()), 5)
        self.assertEqual(len(th.site2()), 6)

    def test_jumps(self):
        s1, s2 = th.stub1(), th.stub2()
        self.assertEqual(s1[-5], 0xE9)
        self.assertEqual(th.CAVE1 + len(s1) + struct.unpack("<i", s1[-4:])[0], th.BACK1)
        self.assertEqual(s1[-10:-5], bytes.fromhex(th.SITE1_ORIG))
        self.assertEqual(s2[-8:-3], b"\x68" + struct.pack("<I", th.RET2))
        self.assertEqual(th.SITE1 + 5 + struct.unpack("<i", th.site1()[1:])[0], th.CAVE1)
        self.assertEqual(th.SITE2 + 5 + struct.unpack("<i", th.site2()[1:5])[0], th.CAVE2)


class OnOff(unittest.TestCase):
    def test_on_off(self):
        g, m = game()
        m.put(th.OUT, b"\x07" * 8)
        h = th.TrickHook(g).__enter__()
        self.assertEqual(m.get(th.SITE1, 5), th.site1())
        self.assertEqual(m.get(th.SITE2, 6), th.site2())
        self.assertEqual(m.get(th.CAVE1, len(th.stub1())), th.stub1())
        self.assertEqual(m.get(th.OUT, 8), bytes(8))
        self.assertIn(h.off, g.on_detach)
        h.off()
        self.assertEqual(m.get(th.SITE1, 5).hex(), th.SITE1_ORIG)
        self.assertEqual(m.get(th.SITE2, 6).hex(), th.SITE2_ORIG)
        self.assertNotIn(h.off, g.on_detach)
        self.assertEqual(th.unhook(g), 0)

    def test_leftover_accepted_and_unhook(self):
        g, m = game()
        th.TrickHook(g).__enter__()      # a killed run: never switched off
        self.assertEqual(th.unhook(g), 2)
        th.TrickHook(g).__enter__().off()
        self.assertEqual(m.get(th.SITE1, 5).hex(), th.SITE1_ORIG)

    def test_refuses_foreign_code(self):
        g, m = game()
        m.put(th.SITE2, b"\xcc" * 6)
        with self.assertRaises(RuntimeError):
            th.TrickHook(g).__enter__()
        self.assertEqual(m.get(th.SITE1, 5).hex(), th.SITE1_ORIG)

    def test_refuses_dirty_cave(self):
        g, m = game()
        m.put(th.CAVE2 + 3, b"\x01")
        with self.assertRaises(RuntimeError):
            th.TrickHook(g).__enter__()

    def test_parse(self):
        b = bytearray(th.HOOK_SIZE)
        struct.pack_into("<I", b, 0, 10)
        for k in range(10):
            struct.pack_into("<4I", b, 4 + 16 * (k % 8), 100 + k, 25, 0x1234 + k, 0x30000)
        hits, ring, _, dump = th.parse(bytes(b))
        self.assertEqual(hits, 10)
        self.assertEqual([r[0] for r in ring], list(range(102, 110)))
        self.assertEqual(len(dump), th.DUMP_SIZE)


class FakeTracer:
    """What gamectl.recover_held uses of a Tracer: stop_all, peek, mem, detach."""

    def __init__(self, mem):
        self.mem = mem
        self.stopped = self.detached = False

    def stop_all(self, deadline):
        self.stopped = True

    def peek(self, addr):
        return self.mem.get(addr, 1)[0]

    def detach(self):
        self.detached = True


class RecoverHeld(unittest.TestCase):
    def test_undoes_hooks_and_tap(self):
        g, m = game()
        th.TrickHook(g).__enter__()                   # a killed tricks10 run
        m.put(snap_real.TAP_SITE, snap_real.tap_call())   # and a killed recorder
        m.put(gamectl.G_FIXED, b"\x01")
        tr = FakeTracer(m)
        had, fixed, unpinned, untapped = gamectl.recover_held(tr)
        self.assertTrue(tr.stopped and tr.detached)
        self.assertEqual((fixed, unpinned, untapped), (1, 0, 3))
        self.assertEqual(m.get(th.SITE1, 5).hex(), th.SITE1_ORIG)
        self.assertEqual(m.get(th.SITE2, 6).hex(), th.SITE2_ORIG)
        self.assertEqual(m.get(snap_real.TAP_SITE, 5).hex(), snap_real.TAP_SITE_ORIG)
        self.assertEqual(m.get(gamectl.G_FIXED, 1), b"\x00")

    def test_nothing_to_undo(self):
        g, m = game()
        tr = FakeTracer(m)
        self.assertEqual(gamectl.recover_held(tr)[3], 0)
        self.assertEqual(m.get(th.SITE1, 5).hex(), th.SITE1_ORIG)


if __name__ == "__main__":
    unittest.main()
