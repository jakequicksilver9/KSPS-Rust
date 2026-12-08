"""Minimal PE reader for kspsOLD.exe: file bytes at a virtual address.

Static reads only (the image on disk, not the live process). Locates the
game folder through tools/compare/dataroot.py.
"""
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.abspath(os.path.join(HERE, "..", "..")))


def exe_path():
    import dataroot  # noqa: E402

    g = dataroot.game_root()
    for c in (os.path.join(g, "Game", "kspsOLD.exe"), os.path.join(g, "kspsOLD.exe")):
        if os.path.exists(c):
            return c
    raise SystemExit("kspsOLD.exe not found under KSPS_GAME")


class Image:
    def __init__(self, path=None):
        self.data = open(path or exe_path(), "rb").read()
        d = self.data
        pe = struct.unpack_from("<I", d, 0x3C)[0]
        nsec = struct.unpack_from("<H", d, pe + 6)[0]
        opt = struct.unpack_from("<H", d, pe + 20)[0]
        self.base = struct.unpack_from("<I", d, pe + 24 + 28)[0]
        self.secs = []
        o = pe + 24 + opt
        for i in range(nsec):
            name = d[o:o + 8].rstrip(b"\0").decode()
            vsize, va, rsize, raw = struct.unpack_from("<IIII", d, o + 8)
            self.secs.append((name, self.base + va, vsize, rsize, raw))
            o += 40

    def section(self, va):
        for s in self.secs:
            if s[1] <= va < s[1] + max(s[2], s[3]):
                return s
        return None

    def read(self, va, n):
        """Bytes at va; None past the raw data (.bss: zero-filled at load)."""
        s = self.section(va)
        if s is None:
            return None
        off = va - s[1]
        if off + n > s[3]:
            return None
        return self.data[s[4] + off:s[4] + off + n]

    def f32(self, va):
        b = self.read(va, 4)
        return None if b is None else struct.unpack("<f", b)[0]

    def u32(self, va):
        b = self.read(va, 4)
        return None if b is None else struct.unpack("<I", b)[0]
