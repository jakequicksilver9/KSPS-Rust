"""Particle emitter types of kspsOLD.exe, read from the binary.

usage: python particles.py [--wavedata]   (prints at most 40 lines; full table to
       .superpowers/lane/particles.txt)

The type table is 0x94e6c0 + 0x80*type (bss). Types 0..3 are copied from the
beach's WAVEDATA record by FUN_005b20f0; types 4.. are written by immediate
stores (`mov dword [addr], imm32`, C7 05) in FUN_005b0640 (0x5b0640..0x5b20ec).
This script scans that byte range for those stores, so every value printed is
read from the file. Field names follow FUN_005b2f80 (spawn) and the draw
callback at 0x4a6900; see VISUALS.md section 1.
"""
import os
import re
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(__file__), '..', 'wavemesh'))
from pe import PE, exe_path  # noqa: E402

LO, HI = 0x5b0640, 0x5b20ec
BASE, STRIDE = 0x94e6c0, 0x80
FIELDS = {  # offset in the type row -> (name, kind)
    0x04: ('size_min', 'f'), 0x14: ('size0', 'f'), 0x18: ('size_rand', 'f'),
    0x1c: ('size1', 'f'), 0x20: ('aspect', 'f'), 0x24: ('col0', 'x'),
    0x28: ('col_rand', 'x'), 0x2c: ('col1', 'x'), 0x30: ('life', 'f'),
    0x34: ('life_rand', 'f'), 0x38: ('count', 'f'),
    0x3c: ('v0_az', 'f'), 0x40: ('v0_pol', 'f'), 0x44: ('v0_spd', 'f'),
    0x48: ('r1_az', 'f'), 0x4c: ('r1_pol', 'f'), 0x50: ('r1_spd', 'f'),
    0x54: ('r2_az', 'f'), 0x58: ('r2_pol', 'f'), 0x5c: ('r2_spd', 'f'),
    0x60: ('r3_az', 'f'), 0x64: ('r3_pol', 'f'), 0x68: ('r3_spd', 'f'),
    0x6c: ('acc_az', 'f'), 0x70: ('acc_pol', 'f'), 0x74: ('acc_mag', 'f'),
    0x78: ('blend', 'i'), 0x7c: ('flags', 'x'),
}


def scan(pe):
    """Linear sweep of FUN_005b0640 with a tiny register tracker: immediate
    stores and stores of a register last loaded with a constant."""
    import capstone
    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
    regs = {}
    stores = {}
    for ins in md.disasm(pe.read(LO, HI - LO), LO):
        m, ops = ins.mnemonic, ins.op_str
        dst = ops.split(',')[0].strip()
        src = ops.split(',', 1)[1].strip() if ',' in ops else ''
        mm = re.match(r'dword ptr \[(0x[0-9a-f]+)\]$', dst)
        if m == 'mov' and mm:
            a = int(mm.group(1), 16)
            v = int(src, 16) if src.startswith('0x') or src.isdigit() else regs.get(src)
            if BASE <= a < BASE + STRIDE * 16:
                stores[a] = None if v is None else v & 0xffffffff
            continue
        if m == 'mov' and dst in REGS:
            regs[dst] = int(src, 16) if (src.startswith('0x') or src.isdigit()) else None
        elif m == 'xor' and dst in REGS and src == dst:
            regs[dst] = 0
        elif m == 'or' and dst in REGS and src in ('0xffffffff', '-1'):
            regs[dst] = 0xffffffff
        elif dst in REGS and m not in ('push', 'cmp', 'test'):
            regs[dst] = None
        if m == 'call':  # cdecl/stdcall: eax, ecx, edx are clobbered; the rest survive
            for r in ('eax', 'ecx', 'edx'):
                regs.pop(r, None)
        # Jumps keep the state: every path into the stores of interest sets
        # esi = 2 (0x5b129e, 0x5b12a8), edi = -1 (0x5b102e), ebx = 0 (0x5b0684).
    return stores


REGS = ('eax', 'ebx', 'ecx', 'edx', 'esi', 'edi', 'ebp')


def fmt(v, kind):
    if v is None:
        return '-'
    if kind == 'x':
        return '%08x' % v
    if kind == 'i':
        return str(struct.unpack('<i', struct.pack('<I', v))[0])
    return '%g' % struct.unpack('<f', struct.pack('<I', v))[0]


def main():
    pe = PE(exe_path())
    st = scan(pe)
    lines = []
    for t in range(4, 16):
        row = BASE + STRIDE * t
        if not any(row <= a < row + STRIDE for a in st):
            continue
        parts = ['%s=%s' % (n, fmt(st.get(row + o), k)) for o, (n, k) in sorted(FIELDS.items())]
        lines.append('type %d: ' % t + ' '.join(parts))
    os.makedirs(os.path.join(os.path.dirname(__file__), '..', '..', '..', '..', '.superpowers', 'lane'),
                exist_ok=True)
    out = os.path.join(os.path.dirname(__file__), '..', '..', '..', '..', '.superpowers', 'lane',
                       'particles.txt')
    open(out, 'w').write('\n'.join(lines) + '\n')
    for ln in lines[:40]:
        print(ln)


if __name__ == '__main__':
    main()
