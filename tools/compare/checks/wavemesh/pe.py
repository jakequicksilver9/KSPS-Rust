"""Read static values from kspsOLD.exe by virtual address (no game data is copied).

usage: python pe.py ADDR[:COUNT[:fmt]] ...   fmt f (float, default), i (int32), x (hex dword)
"""
import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(__file__), '..', '..'))


def exe_path():
    import dataroot  # type: ignore
    p = os.path.join(dataroot.game(), 'kspsOLD.exe')
    if not os.path.exists(p):
        dataroot.skip('kspsOLD.exe not found at %s' % p)
        raise SystemExit(0)
    return p


class PE:
    def __init__(self, path):
        self.b = open(path, 'rb').read()
        pe = struct.unpack_from('<I', self.b, 0x3c)[0]
        nsec = struct.unpack_from('<H', self.b, pe + 6)[0]
        opt = struct.unpack_from('<H', self.b, pe + 20)[0]
        self.base = struct.unpack_from('<I', self.b, pe + 24 + 28)[0]
        self.secs = []
        o = pe + 24 + opt
        for i in range(nsec):
            name = self.b[o:o + 8].rstrip(b'\0').decode()
            vsz, va, rsz, raw = struct.unpack_from('<IIII', self.b, o + 8)
            self.secs.append((name, self.base + va, vsz, rsz, raw))
            o += 40

    def read(self, va, n):
        for name, sva, vsz, rsz, raw in self.secs:
            if sva <= va < sva + max(vsz, rsz):
                off = va - sva
                if off + n <= rsz:
                    return self.b[raw + off: raw + off + n]
                return None  # zero-initialised (bss) part
        return None

    def f32(self, va, n=1):
        d = self.read(va, 4 * n)
        return None if d is None else list(struct.unpack('<%df' % n, d))

    def i32(self, va, n=1):
        d = self.read(va, 4 * n)
        return None if d is None else list(struct.unpack('<%di' % n, d))


def main(argv):
    pe = PE(exe_path())
    if not argv:
        for s in pe.secs:
            print(s[0], hex(s[1]), hex(s[2]), hex(s[3]))
        return
    for a in argv:
        parts = a.split(':')
        va = int(parts[0], 16)
        n = int(parts[1]) if len(parts) > 1 else 1
        fmt = parts[2] if len(parts) > 2 else 'f'
        v = pe.i32(va, n) if fmt in 'ix' else pe.f32(va, n)
        if v is None:
            print('%08x: (bss / not in file)' % va)
        elif fmt == 'x':
            print('%08x: %s' % (va, ' '.join('%08x' % (x & 0xffffffff) for x in v)))
        else:
            print('%08x: %s' % (va, ' '.join('%.6g' % x if fmt == 'f' else str(x) for x in v)))


if __name__ == '__main__':
    main(sys.argv[1:])
