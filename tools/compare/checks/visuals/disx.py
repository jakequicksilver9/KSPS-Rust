"""Disassemble kspsOLD.exe (capstone) from VA until N instructions or a RET.

usage: python disx.py VA [count] [--noret]
Memory operands with an absolute address in the image are annotated with the
f32 / i32 value stored there (static data only; bss prints '-').
"""
import os
import re
import struct
import sys

import capstone

sys.path.insert(0, os.path.join(os.path.dirname(__file__), '..', 'wavemesh'))
from pe import PE, exe_path  # noqa: E402


def dis(pe, va, count=200, stop_ret=True):
    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
    data = pe.read(va, count * 15) or b''
    out = []
    for ins in md.disasm(data, va):
        note = ''
        for m in re.finditer(r'\[(0x[0-9a-f]{6,8})\]|(?<![\w+-])(0x[0-9a-f]{6})\b', ins.op_str):
            a = int(m.group(1) or m.group(2), 16)
            if 0x600000 <= a < 0xb00000:
                d = pe.read(a, 4)
                if d is None:
                    note += ' [%x]=-' % a
                else:
                    f, = struct.unpack('<f', d)
                    i, = struct.unpack('<i', d)
                    note += ' [%x]=%g/0x%x' % (a, f, i & 0xffffffff)
        out.append('%08x  %-7s %s%s' % (ins.address, ins.mnemonic, ins.op_str,
                                        ('   ;' + note) if note else ''))
        if len(out) >= count or (stop_ret and ins.mnemonic == 'ret'):
            break
    return out


if __name__ == '__main__':
    pe = PE(exe_path())
    args = [a for a in sys.argv[1:] if not a.startswith('--')]
    print('\n'.join(dis(pe, int(args[0], 16), int(args[1]) if len(args) > 1 else 200,
                        '--noret' not in sys.argv)))
