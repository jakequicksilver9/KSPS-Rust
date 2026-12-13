"""Per-row BEACHDATA values that the level branches read (row numbers only).

Usage: py tools/compare/checks/level_branches/rows.py [col ...]
Default columns: 7 (break direction), 39 (free-surf session limit, read by
FUN_00577760 at 0x5777b1), 40, 42, 43 (FUN_00515900's group key).
Prints one line per row to the console; nothing is written to a tracked path.
"""
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, '..', '..', '..'))       # tools/
sys.path.insert(0, os.path.join(HERE, '..', '..'))             # tools/compare
import st2  # noqa: E402


def game_root():
    try:
        import dataroot
        return dataroot.game_root()
    except Exception:
        return os.environ.get('KSPS_GAME', "C:/Projs/KSPS/Kelly Slater's Pro Surfer")


def table():
    g = game_root()
    for p in (os.path.join(g, 'Game', 'Data', 'SYSTEM.ST2'), os.path.join(g, 'Data', 'SYSTEM.ST2')):
        if os.path.exists(p):
            with st2.Stash(p) as st:
                text = st.read(st.find('BEACHDATA.DAT'))
            text = text.split(b'\0')[0].decode('ascii')
            return [[x.strip() for x in l.split(',')] for l in text.splitlines() if l.strip()]
    raise SystemExit('SYSTEM.ST2 not found')


if __name__ == '__main__':
    cols = [int(c) for c in sys.argv[1:]] or [7, 39, 40, 42, 43]
    rows = table()
    print('rows:', len(rows), ' columns:', cols)
    for i, r in enumerate(rows):
        print(f'{i:2d}', ' '.join(f'c{c}={r[c]}' for c in cols))
