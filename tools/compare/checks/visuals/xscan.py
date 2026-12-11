"""Linear-sweep kspsOLD.exe's .text and list instructions whose operands mention a pattern.

usage: python xscan.py PATTERN [PATTERN..] [--out F]
PATTERN is a regex matched against capstone's operand text, e.g. '0xca8\\]' for a
displacement or '0x930d88' for an absolute address. Prints at most 40 lines; with
--out the full list goes to F. A linear sweep can desync inside data; treat a hit as a
lead to confirm with disx.py.
"""
import os
import re
import sys

import capstone

sys.path.insert(0, os.path.join(os.path.dirname(__file__), '..', 'wavemesh'))
from pe import PE, exe_path  # noqa: E402


def main(argv):
    out = None
    if '--out' in argv:
        i = argv.index('--out')
        out = argv[i + 1]
        argv = argv[:i] + argv[i + 2:]
    pats = [re.compile(p) for p in argv]
    pe = PE(exe_path())
    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
    md.skipdata = True
    hits = []
    for name, sva, vsz, rsz, raw in pe.secs:
        if name != '.text':
            continue
        code = pe.b[raw:raw + min(vsz, rsz)]
        for addr, size, mn, op in md.disasm_lite(code, sva):
            if any(p.search(op) for p in pats):
                hits.append('%08x  %-7s %s' % (addr, mn, op))
    if out:
        with open(out, 'w') as f:
            f.write('\n'.join(hits) + '\n')
    for h in hits[:40]:
        print(h)
    if len(hits) > 40:
        print('... %d hits, full list in %s' % (len(hits), out or '(use --out)'))


if __name__ == '__main__':
    main(sys.argv[1:])
