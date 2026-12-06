"""Emit limits.rs settle_matches_account's cases (CARRIED.md 1).

The inputs are seven (rows R, target T, u) triples, copied from the test
as commit 5612f94 wrote it; that commit does not say which records they
came from, and their source is not recoverable from the repository.
The expected values are
carried_model.py's: quat_game(R), slerp_game(quat_game(R), quat_game(T),
u) (normalised, FUN_004d6000) and rows_game of that. Prints the Rust case
lines; compare with the test's array.

    python tools/compare/checks/carried/emit_settle_cases.py
"""
import os
import struct
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import carried_model as cm  # noqa: E402

INPUTS = [
    ((0x3f7490ef, 0x3d707abd, 0xbe944a51, 0x00000000, 0x3f7ae5a5, 0x3e4b6ff9, 0x3e974e6d, 0xbe4259e6, 0x3f6fb0ed), (0x3f7490ef, 0x00000000, 0xbe974e6d, 0x00000000, 0x3f800000, 0x00000000, 0x3e974e6d, 0x00000000, 0x3f7490ef), 0x3f000000),
    ((0xbf79b463, 0xbb8aa7ed, 0xbe61a6e6, 0xbdbc51ad, 0x3f6a9d17, 0x3ec761d7, 0x3e4d1d10, 0x3eccda91, 0xbf64f19c), (0xbf7890b7, 0x00000000, 0xbe74fdc7, 0x00000000, 0x3f800000, 0x00000000, 0x3e74fdc7, 0x00000000, 0xbf7890b7), 0x3d088880),
    ((0x3e81420e, 0x3e8516cc, 0x3f6e9a1d, 0xbf37a4a6, 0x3f325b5f, 0x00000000, 0xbf263c51, 0xbf2b29a0, 0x3eb986f5), (0x3eb986f5, 0x00000000, 0x3f6e9a1d, 0x00000000, 0x3f800000, 0x00000000, 0xbf6e9a1d, 0x00000000, 0x3eb986f5), 0x3f800000),
    ((0x3f7ffcb9, 0x36a7c4f4, 0xbc23d656, 0x00000000, 0x3f7ffffe, 0x3a03126e, 0x3c23d657, 0xba0310c0, 0x3f7ffcb7), (0x3f7ffcb9, 0x00000000, 0xbc23d657, 0x00000000, 0x3f800000, 0x00000000, 0x3c23d657, 0x00000000, 0x3f7ffcb9), 0x3ecccccd),
    ((0x3f43ccb3, 0x00000000, 0xbf24eb73, 0x3ec56654, 0xbf4d17bf, 0x3eea5c78, 0xbf041fd7, 0xbf193578, 0xbf1cdd15), (0x3f43ccb3, 0x00000000, 0xbf24eb73, 0x00000000, 0x3f800000, 0x00000000, 0x3f24eb73, 0x00000000, 0x3f43ccb3), 0x3e800000),
    ((0xbf08eee4, 0x3e1081c3, 0x3f5542c3, 0xbd9c27a1, 0xbf7d7026, 0x3df3325a, 0x3f576aa4, 0x00000000, 0x3f0a5140), (0xbed51133, 0x00000000, 0x3f68c7b7, 0x00000000, 0x3f800000, 0x00000000, 0xbf68c7b7, 0x00000000, 0xbed51133), 0x3f19999a),
    ((0x3f7fffde, 0x368637b2, 0xbb031258, 0x00000000, 0x3f7fffde, 0x3b031269, 0x3b031269, 0xbb031258, 0x3f7fffbc), (0x3f800000, 0x00000000, 0x80000000, 0x00000000, 0x3f800000, 0x00000000, 0x00000000, 0x00000000, 0x3f800000), 0x3f000000),
]


def fl(b):
    return np.float32(struct.unpack("<f", struct.pack("<I", b))[0])


def bits(x):
    return "f32::from_bits(0x%08x)" % struct.unpack("<I", struct.pack("<f", float(np.float32(x))))[0]


def vec(v):
    return "[" + ", ".join(bits(x) for x in v) + "]"


def rows(m):
    return "[" + ", ".join(vec(r) for r in m) + "]"


def main():
    for r, t, u in INPUTS:
        R = np.array([fl(b) for b in r], np.float32).reshape(3, 3)
        T = np.array([fl(b) for b in t], np.float32).reshape(3, 3)
        uu = fl(u)
        qa = cm.quat_game(R)
        q = cm.slerp_game(qa, cm.quat_game(T), uu)
        out = cm.rows_game(q)
        print("            (%s, %s, %s, %s, %s, %s)," % (rows(R), rows(T), bits(uu), vec(qa), vec(q), rows(out)))


if __name__ == "__main__":
    main()
