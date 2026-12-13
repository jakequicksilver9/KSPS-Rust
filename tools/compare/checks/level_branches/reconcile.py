"""Union of scan.py (Ghidra export) and sweep.py (capstone over .text): every
access of the level word [*0x71bff4 + 0x268].

Run scan.py and sweep.py first. Prints the headline counts (at most 40 lines)
and writes .superpowers/lane/level_union.tsv (address, source, instruction).

HAND lists accesses neither scan resolves on its own, each traced by hand:
  0x483fa7  ECX = [0x71bff4] at 0x483f51; reached through the merge at 0x483f81
  0x50effd, 0x50f0aa, 0x50f5fa, 0x50f617
            FUN_0050e2b0's ESI is its `this`, the same object as *0x71bff4: it
            hands ESI to FUN_00510800 (0x50e5df), which sets bit 0x10 of
            this+0xf6, the pause bit REAL_TAP.md reads at *(0x71bff4)+0xf6; and
            it indexes BEACHDATA with this+0x268 (0x50f003..0x50f012)
  0x50dfe0  FUN_0050dfc0 is called from FUN_0050e050 (0x50e10b) with ECX = EBP
            = that function's `this`, which FUN_0050e2b0 passes as ESI (0x50e40c)
  0x50dd0e  write: FUN_0050dd00 is called from FUN_0050dd20 with its `this`,
            which FUN_00514770 passes (0x514b7e) -- the same object (write)
"""
import os

HERE = os.path.dirname(os.path.abspath(__file__))
LANE = os.path.join(HERE, '..', '..', '..', '..', '.superpowers', 'lane')

HAND = {
    '00483fa7': ('read', 'cmp dword ptr [ecx + 0x268], 0xc'),
    '0050effd': ('read', 'mov eax, dword ptr [esi + 0x268]'),
    '0050f0aa': ('read', 'mov esi, dword ptr [esi + 0x268]'),
    '0050f5fa': ('read', 'mov edx, dword ptr [esi + 0x268]'),
    '0050f617': ('read', 'mov edx, dword ptr [esi + 0x268]'),
    '0050dfe0': ('read', 'mov eax, dword ptr [ecx + 0x268]'),
    '0050dd0e': ('write', 'mov dword ptr [ecx + 0x268], eax'),
}


def main():
    sc = {}
    for l in open(os.path.join(LANE, 'level_reads.tsv'), encoding='utf-8'):
        f = l.rstrip('\n').split('\t')
        if f[2].startswith('level'):
            sc[f[1]] = ('write' if 'write' in f[2] else 'read', f[3], f[0])
    sw = {}
    for l in open(os.path.join(LANE, 'sweep.tsv')):
        f = l.rstrip('\n').split('\t')
        if f[1] == 'level':
            sw[f[0]] = ('write' if f[2].startswith('mov dword ptr [') else 'read', f[2])
    union = {}
    for a, v in sc.items():
        union[a] = (v[0], 'export' + ('+sweep' if a in sw else ''), v[1], v[2])
    for a, v in sw.items():
        if a not in union:
            union[a] = (v[0], 'sweep (export hole)', v[1], '')
    for a, v in HAND.items():
        if a not in union:
            union[a] = (v[0], 'hand', v[1], '')
    with open(os.path.join(LANE, 'level_union.tsv'), 'w') as fh:
        for a in sorted(union):
            fh.write('\t'.join((a,) + union[a]) + '\n')
    reads = [a for a, v in union.items() if v[0] == 'read']
    writes = [a for a, v in union.items() if v[0] == 'write']
    print(f'export scan level accesses: {len(sc)}; sweep: {len(sw)}; hand: {len(HAND)}')
    print(f'union: {len(union)} accesses = {len(reads)} reads + {len(writes)} writes {sorted(writes)}')
    print(f'only in export: {len([a for a in sc if a not in sw])}; only in sweep: '
          f'{len([a for a in sw if a not in sc])}')
    print(f'detail: {os.path.abspath(os.path.join(LANE, "level_union.tsv"))}')


if __name__ == '__main__':
    main()
