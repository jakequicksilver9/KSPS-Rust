"""Read constants from kspsOLD.exe by virtual address (floats, dwords, switch tables).

Usage: py pe.py f32 0x669f90 [...] | py pe.py u32 0x4bb290 COUNT
"""
import os, struct, sys

def exe_path():
    g = os.environ.get('KSPS_GAME') or "C:/Projs/KSPS/Kelly Slater's Pro Surfer"
    for p in (os.path.join(g, 'Game', 'kspsOLD.exe'), os.path.join(g, 'kspsOLD.exe')):
        if os.path.exists(p):
            return p
    raise SystemExit('kspsOLD.exe not found under KSPS_GAME')

class PE:
    def __init__(self, path=None):
        self.b = open(path or exe_path(), 'rb').read()
        pe = struct.unpack_from('<I', self.b, 0x3c)[0]
        nsec = struct.unpack_from('<H', self.b, pe + 6)[0]
        opt = struct.unpack_from('<H', self.b, pe + 20)[0]
        self.base = struct.unpack_from('<I', self.b, pe + 24 + 28)[0]
        self.secs = []
        o = pe + 24 + opt
        for i in range(nsec):
            vs, va, rawsz, raw = struct.unpack_from('<IIII', self.b, o + 8)
            self.secs.append((self.base + va, max(vs, rawsz), raw, rawsz))
            o += 40
    def off(self, va):
        for s, sz, raw, rawsz in self.secs:
            if s <= va < s + sz:
                if va - s >= rawsz:
                    return None  # BSS: zero-filled, set at run time
                return raw + va - s
        return None
    def u32(self, va):
        o = self.off(va)
        return None if o is None else struct.unpack_from('<I', self.b, o)[0]
    def f32(self, va):
        o = self.off(va)
        return None if o is None else struct.unpack_from('<f', self.b, o)[0]
    def f64(self, va):
        o = self.off(va)
        return None if o is None else struct.unpack_from('<d', self.b, o)[0]

if __name__ == '__main__':
    p = PE()
    kind = sys.argv[1]
    if kind == 'u32' and len(sys.argv) == 4:
        a, n = int(sys.argv[2], 16), int(sys.argv[3])
        for i in range(n):
            v = p.u32(a + 4 * i)
            print(f'[{i}] 0x{v:08x}' if v is not None else f'[{i}] bss')
    else:
        for a in sys.argv[2:]:
            v = getattr(p, kind)(int(a, 16))
            print(a, v)
