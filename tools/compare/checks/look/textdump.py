"""Linear-sweep kspsOLD.exe's .text once and write every instruction to a file.

usage: python textdump.py [OUT]   (default .superpowers/lane/text.asm)
One line per instruction: 'ADDR  MNEMONIC OPERANDS'. Search the file with grep
instead of disassembling again. A linear sweep can desync inside data; confirm a
hit with disx.py (tools/compare/checks/visuals/disx.py) from a known entry.
Prints one line.
"""
import os
import sys

import capstone

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, '..', 'wavemesh'))
from pe import PE, exe_path  # noqa: E402


def main(argv):
    out = argv[0] if argv else os.path.join(HERE, '..', '..', '..', '..', '.superpowers', 'lane', 'text.asm')
    pe = PE(exe_path())
    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
    md.skipdata = True
    n = 0
    with open(out, 'w') as f:
        for name, sva, vsz, rsz, raw in pe.secs:
            if name != '.text':
                continue
            code = pe.b[raw:raw + min(vsz, rsz)]
            for addr, size, mn, op in md.disasm_lite(code, sva):
                f.write('%08x  %-7s %s\n' % (addr, mn, op))
                n += 1
    print('%d instructions -> %s' % (n, os.path.normpath(out)))


if __name__ == '__main__':
    main(sys.argv[1:])
