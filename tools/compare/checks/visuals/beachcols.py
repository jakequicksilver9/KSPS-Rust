"""Print BEACHDATA.DAT columns (read in place from SYSTEM.ST2) for every beach.

usage: python beachcols.py COL[-COL] ...   e.g. 83-87 20-34
Column numbering as in crates/ksps-formats/src/beachdata.rs: 0..6 are the
names, column 7 is record dword 0 (0x6e9910 + 0x214*level), so column N is
the dword at 0x6e9910 + 4*(N-7) of the level's record.
"""
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, '..', '..', '..'))
sys.path.insert(0, os.path.join(HERE, '..', '..'))
import st2  # noqa: E402
import dataroot  # noqa: E402


def rows():
    p = os.path.join(dataroot.game(), 'Data', 'SYSTEM.ST2')
    with st2.Stash(p) as st:
        text = st.read(st.find('BEACHDATA.DAT')).decode('latin-1')
    out = []
    for ln in text.split('\n'):
        s = ln.strip()
        if not s or s.startswith('//'):
            continue
        f = [x.strip() for x in s.split(',')]
        if len(f) >= 88:
            out.append(f)
    return out


def cols(args):
    c = []
    for a in args:
        lo, _, hi = a.partition('-')
        c += list(range(int(lo), int(hi or lo) + 1))
    return c


if __name__ == '__main__':
    cs = cols(sys.argv[1:])
    print('%-12s' % 'beach' + ''.join('%11s' % ('c%d' % c) for c in cs))
    for f in rows()[:40]:
        print('%-12s' % f[2][:12] + ''.join('%11s' % f[c][:10] for c in cs))
