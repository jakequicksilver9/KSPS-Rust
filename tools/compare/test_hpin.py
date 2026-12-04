#!/usr/bin/env python3
"""coverage_real.HPin and gamectl's detach hook against a fake /proc/<pid>/mem.

Needs Linux (gamectl loads libc): python3 -m unittest test_hpin, in WSL.
No game is touched.
"""
import os
import struct
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import coverage_real as cr  # noqa: E402
import gamectl              # noqa: E402


class FakeMem:
    """A sparse, seekable stand-in for /proc/<pid>/mem."""

    def __init__(self):
        self.b = {}
        self.pos = 0
        self.closed = False

    def seek(self, a):
        self.pos = a

    def read(self, n):
        out = bytes(self.b.get(self.pos + i, 0) for i in range(n))
        self.pos += n
        return out

    def write(self, data):
        if self.closed:
            raise ValueError("closed")
        for i, x in enumerate(data):
            self.b[self.pos + i] = x
        self.pos += len(data)
        return len(data)

    def close(self):
        self.closed = True

    def put(self, a, data):
        for i, x in enumerate(data):
            self.b[a + i] = x

    def get(self, a, n):
        return bytes(self.b.get(a + i, 0) for i in range(n))


def game(patched=()):
    """A Game with a fake mem holding the clamp's original code (or the patched
    bytes at the addresses in `patched`) and 1/60 at ONE_60."""
    m = FakeMem()
    m.put(cr.ONE_60, struct.pack("<f", 1 / 60))
    for a, (orig, new) in cr.H_PATCH.items():
        m.put(a, bytes.fromhex(new if a in patched else orig))
    g = gamectl.Game()
    g.pid, g.mem = 1, m
    g.original = m.get(gamectl.BP_ADDR, 1)[0]
    return g, m


def code(m):
    return {a: m.get(a, len(o) // 2).hex() for a, (o, n) in cr.H_PATCH.items()}


ORIG = {a: o for a, (o, n) in cr.H_PATCH.items()}
NEW = {a: n for a, (o, n) in cr.H_PATCH.items()}


class HPinTest(unittest.TestCase):
    def test_patch_and_off(self):
        g, m = game()
        pin = cr.HPin(g).__enter__()
        self.assertEqual(code(m), NEW)
        self.assertFalse(pin.leftover)
        pin.off()
        self.assertEqual(code(m), ORIG)
        self.assertEqual(g.on_detach, [])
        pin.off()                         # twice is harmless
        self.assertEqual(code(m), ORIG)

    def test_detach_restores(self):
        """What a signal does: gamectl's handler calls detach(), which nulls
        g.mem; the hook must restore the clamp before that."""
        g, m = game()
        pin = cr.HPin(g).__enter__()
        g.detach()
        self.assertIsNone(g.mem)
        self.assertTrue(m.closed)
        self.assertEqual(code(m), ORIG)
        self.assertFalse(pin.on)
        pin.off()                         # Rig.close after the signal path: no-op

    def test_signal_handler_restores(self):
        g, m = game()
        cr.HPin(g).__enter__()
        with self.assertRaises(SystemExit):
            g._on_signal(15, None)
        self.assertEqual(code(m), ORIG)

    def test_leftover_pin_restored(self):
        for patched in (list(cr.H_PATCH), [0x51010C]):
            g, m = game(patched)
            pin = cr.HPin(g).__enter__()
            self.assertTrue(pin.leftover)
            self.assertEqual(code(m), NEW)
            pin.off()
            self.assertEqual(code(m), ORIG)

    def test_foreign_code_refused(self):
        g, m = game()
        m.put(0x5100EC, b"\xde\xad\xbe\xef")
        with self.assertRaises(RuntimeError):
            cr.HPin(g).__enter__()
        self.assertEqual(g.on_detach, [])

    def test_unpin_h(self):
        g, m = game(list(cr.H_PATCH))
        self.assertEqual(cr.unpin_h(g), 3)
        self.assertEqual(code(m), ORIG)
        self.assertEqual(cr.unpin_h(g), 0)

    def test_failing_hook_does_not_stop_detach(self):
        g, m = game()

        def boom():
            raise OSError("gone")
        g.on_detach.append(boom)
        cr.HPin(g).__enter__()
        g.detach()
        self.assertEqual(code(m), ORIG)
        self.assertIsNone(g.mem)


if __name__ == "__main__":
    unittest.main()
