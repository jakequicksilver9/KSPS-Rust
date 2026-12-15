"""Check the static facts LOOK_COLUMNS.md rests on, read from kspsOLD.exe.

usage: python check_look.py [--data] [--out FILE]
Reads only the binary (capstone linear sweep of .text plus constants). With
--data it also scans the install's stashes for LENSFLARE.ENT and prints
aggregate counts only (no values). Prints one PASS/FAIL line per fact (at most
40 lines); the instruction lists behind each fact go to FILE (default
.superpowers/lane/look_check.txt). Exit status 1 if any fact fails.
"""
import glob
import os
import re
import struct
import sys

import capstone

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, '..', 'wavemesh'))
from pe import PE, exe_path  # noqa: E402

ROOT = os.path.normpath(os.path.join(HERE, '..', '..', '..', '..'))


def sweep(pe):
    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
    md.skipdata = True
    out = []
    for name, sva, vsz, rsz, raw in pe.secs:
        if name != '.text':
            continue
        code = pe.b[raw:raw + min(vsz, rsz)]
        for addr, size, mn, op in md.disasm_lite(code, sva):
            out.append((addr, mn, op))
    return out


def dis(pe, va, n):
    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
    return [(i.address, i.mnemonic, i.op_str) for i in md.disasm(pe.read(va, n * 15), va)][:n]


def refs(text, addrs):
    pat = re.compile(r'0x(%s)\b' % '|'.join('%x' % a for a in addrs))
    return [(a, m, o) for a, m, o in text if pat.search(o)]


def inside(hits, ranges):
    return [h for h in hits if not any(lo <= h[0] < hi for lo, hi in ranges)]


def f32(pe, va):
    return struct.unpack('<f', pe.read(va, 4))[0]


def main(argv):
    out = os.path.join(ROOT, '.superpowers', 'lane', 'look_check.txt')
    if '--out' in argv:
        out = argv[argv.index('--out') + 1]
    pe = PE(exe_path())
    text = sweep(pe)
    detail, results = [], []

    def fact(name, ok, lines=()):
        results.append(('PASS' if ok else 'FAIL') + '  ' + name)
        detail.append('== ' + name)
        detail.extend('%08x  %-7s %s' % h if isinstance(h, tuple) else str(h) for h in lines)

    # T31: the 15 globals of columns 20..34 and the 0x80 at 0x684690.
    cols = [0x684668, 0x952b40, 0x68466c, 0x952b44, 0x684670, 0x952b48, 0x684674,
            0x684678, 0x68467c, 0x684680, 0x684688, 0x68468c, 0x948d94, 0x948d98,
            0x948d9c, 0x684690]
    h = refs(text, cols)
    # FUN_005c2d20 (copy), FUN_005c5920 (debug menu), FUN_005b46b0 (lightning: 27, 29),
    # FUN_005c4820 (normalise 32..34), 0x5c2c90 (static default of 32..34)
    known = [(0x5c2d20, 0x5c314c), (0x5c5920, 0x5c67b3), (0x5b46b0, 0x5b4bb6),
             (0x5c4820, 0x5c48c2), (0x5c2c90, 0x5c2cb9)]
    fact('T31 cols 20-34 globals: every reference is in the copy, the debug menu, '
         'the lightning flash or the sun normaliser (%d refs)' % len(h),
         not inside(h, known), h)
    # A load is any reference whose memory operand is the source: mov reg, [g];
    # fld/fmul/fadd... [g]; push dword ptr [g]. Stores and address pushes are not loads.
    def is_load(m, o):
        if '[' not in o:
            return False
        if m == 'mov':
            return not o.startswith('dword ptr') and not o.startswith('byte ptr')
        return not m.startswith('fst') and m not in ('lea',)
    loads = [x for x in h if is_load(x[1], x[2])]
    got = {int(re.search(r'\[(0x[0-9a-f]+)\]', x[2]).group(1), 16) for x in loads}
    fact('T31 loads of the 16 globals: only 0x684678, 0x684680 (lightning) and 0x948d94..9c '
         '(sun normaliser); loaded set %s' % sorted(hex(g) for g in got),
         got <= {0x684678, 0x684680, 0x948d94, 0x948d98, 0x948d9c}
         and not inside(loads, [(0x5b46b0, 0x5b4bb6), (0x5c4820, 0x5c48c2)]), loads)
    # Base + offset: an immediate or an indexed displacement that lies inside a block or
    # up to 0x40 bytes below it could reach it. Each such site must be a static strcpy
    # initialiser whose string ends before the block, or the per-view byte 0x948d70 + view.
    blocks = [(0x684668, 0x684694), (0x952b40, 0x952b4c), (0x948d94, 0x948da4),
              (0x90e3f8, 0x90e408)]
    near = []
    for i, (a, m, o) in enumerate(text):
        if 0x5c5920 <= a < 0x5c67b3:
            continue  # the debug menu pushes the addresses themselves (counted above)
        for mm in re.finditer(r'(\[[^\]]*\])|(0x[0-9a-f]+)', o):
            br, im = mm.group(1), mm.group(2)
            vals = re.findall(r'0x[0-9a-f]+', br) if br and re.search(r'e[a-z]{2}', br) else (
                [im] if im else [])
            for hx in vals:
                v = int(hx, 16)
                for lo, hi in blocks:
                    if lo - 0x40 <= v < hi and not (br is None and v >= lo and m == 'push'):
                        near.append((i, a, m, o, v, lo))
    bad_near = []
    for i, a, m, o, v, lo in near:
        prev = text[i - 1] if i else (0, '', '')
        src = re.fullmatch(r'eax, (0x[0-9a-f]+)', prev[2]) if prev[1] == 'mov' else None
        if src and text[i + 1][1] == 'sub':
            n = pe.read(int(src.group(1), 16), 64).split(b'\0')[0]
            if v + len(n) + 1 <= lo:
                continue
        if v == 0x948d70 and m == 'mov' and 'byte ptr' in o:
            continue  # one byte per view (0x5b5c0c, 0x5b645a): ends below 0x948d94
        if (lo <= v < lo + 0x10) and 0x5c2c90 <= a < 0x5c2cf8:
            continue
        bad_near.append((a, m, o))
    fact('T31 no base+offset path reaches the blocks (%d near sites: strcpy initialisers '
         'ending short, per-view bytes)' % len(near), not bad_near, bad_near)
    ptrs = []
    for name, sva, vsz, rsz, raw in pe.secs:
        if name == '.text':
            continue
        data = pe.b[raw:raw + rsz]
        for k in range(0, len(data) - 3, 4):
            v = struct.unpack_from('<I', data, k)[0]
            if any(lo - 0x40 <= v < hi for lo, hi in blocks):
                ptrs.append((sva + k, v))
    # 0x66a2f0 holds 0x952b30 in the image, but 0x4eadb0/0x4eadcc overwrite the slot with
    # the *value* of the dword 0x952b30 (an object pointer, stored at 0x5bad74); not a base.
    copy = dis(pe, 0x4eadb0, 1)[0][2] == 'ecx, dword ptr [0x952b30]' and \
        dis(pe, 0x4eadcc, 1)[0][2] == 'dword ptr [0x66a2f0], ecx'
    odd = [p for p in ptrs if not (p == (0x66a2f0, 0x952b30) and copy)]
    fact('T31 no data-section pointer into (or 0x40 below) the blocks (%d checked away: '
         '0x66a2f0 is overwritten by value at 0x4eadcc)' % (len(ptrs) - len(odd)), not odd,
         ['%08x -> %08x' % p for p in ptrs])
    sun = refs(text, [0x90e3f8, 0x90e3fc, 0x90e400, 0x90e404])
    fact('T31 normalised sun 0x90e3f8..0x90e404 is written only (default 0x5c2cd0, '
         'FUN_005c4820), never read elsewhere',
         not inside(sun, [(0x5c2cd0, 0x5c2cf8), (0x5c4820, 0x5c48c2)]), sun)
    rec = [x for x in text if re.search(r'0x6e99(4[4-9a-f]|[5-7][0-9a-f])\]', x[2])]
    fact('T31 record columns 20-34 read only at FUN_005c2d20 and 0x5b4aa4/0x5b4aaa',
         not inside(rec, [(0x5c2d20, 0x5c2e20), (0x5b4aa4, 0x5b4ab0)]), rec)
    def used(site, const, mn):
        ins = dis(pe, site, 1)[0]
        return ins[0] == site and ins[1] == mn and ('0x%x' % const) in ins[2]
    fact('T31 lightning step 500 (0x684008) loaded at 0x5b48de and 0x5b492b',
         abs(f32(pe, 0x684008) - 500.0) < 1e-3 and used(0x5b48de, 0x684008, 'fmul')
         and used(0x5b492b, 0x684008, 'fld'))

    # T32: lens flare.
    c = refs(text, [0x6e9984, 0x6e9988, 0x6e998c])
    fact('T32 cols 36-38 read only in FUN_0050e2b0 (create) and FUN_0053d220 (occlusion)',
         not inside(c, [(0x50f012, 0x50f040), (0x53d298, 0x53d2b0)]), c)
    occ = dis(pe, 0x53d220, 40)
    pushes = [o for a, m, o in occ if m == 'push']
    fact('T32 occlusion test reads markers 0x2c, 0x2d, 0x2e',
         pushes[:3] == ['0x2c', '0x2d', '0x2e'], occ[:30])
    # (constant, value, instruction that loads it, mnemonic)
    want = [(0x62e3b4, 0.5, 0x53db27, 'fcomp'), (0x62e3b4, 0.5, 0x53db40, 'fsub'),
            (0x62e47c, 0.2, 0x53db53, 'fmul'), (0x639004, 0.2, 0x53db69, 'fcomp'),
            (0x639004, 0.2, 0x53dbad, 'fld'), (0x62e424, 0.001, 0x53dbb3, 'fadd'),
            (0x67bc84, 4.0, 0x53dd72, 'fmul'), (0x62ea08, 255.0, 0x53ddb3, 'fmul'),
            (0x638fe8, 1e-5, 0x53d335, 'fld'), (0x62e364, 1 / 32767.0, 0x53cfeb, 'fmul')]
    bad = ['%x=%g want %g at %x' % (c, f32(pe, c), v, s) for c, v, s, mn in want
           if abs(f32(pe, c) - v) > 1e-6 * max(1, v) or not used(s, c, mn)]
    p11 = struct.unpack('<d', pe.read(0x639548, 8))[0]
    pw = dis(pe, 0x53db36, 5)
    fact('T32 draw constants tied to their loads (0.5, 0.2, 0.2+0.001, 4, 255, 1e-5, '
         '1/32767; pow(%g, .) at 0x53db36/0x53db48)' % p11,
         not bad and p11 == 11.0 and used(0x53db36, 0x639548, 'fld')
         and any(m == 'call' and o == '0x6097a0' for a, m, o in pw), bad)
    ctor = dis(pe, 0x53ce32, 4)
    fact('T32 parser sets each flare texture to blend mode 3 (push 3; call 0x53a0f0)',
         any(m == 'push' and o == '3' for a, m, o in ctor)
         and any(m == 'call' and o == '0x53a0f0' for a, m, o in ctor), ctor)
    dflt = dis(pe, 0x53c960, 12)
    fact('T32 losfreq default 0.2 (FUN_0053c960 stores 0x3e4ccccd at +0x2e8)',
         any('0x2e8], 0x3e4ccccd' in o for a, m, o in dflt), dflt)
    upd = dis(pe, 0x53d4cf, 8)
    fact('T32 visibility target is 0 in zone 9 (cmp [eax+0xdb4], 9)',
         any('0xdb4], 9' in o for a, m, o in upd), upd)

    # T33: column 42.
    b = dis(pe, 0x521e40, 120)
    ids = [o for a, m, o in b if m == 'push' and o.startswith('0x') and o in
           ('0x5c', '0x5d', '0x63', '0x5f', '0x5e')]
    fact('T33 col 42: 0 hides section ids 0x5c,0x5d; 1 hides 0x63,0x5f,0x5e (order %s)'
         % ','.join(ids), ids == ['0x5c', '0x5d', '0x63', '0x5f', '0x5e'], b[:12])
    fact('T33 col 42 is overridden unless options +0x190 == -1',
         any(o == 'eax, dword ptr [edx + 0x190]' for a, m, o in b)
         and any(o == 'eax, -1' for a, m, o in b))
    v = dis(pe, 0x5fa2ee, 6)
    fact('T33 draw flag 0x80 (sign of byte +0xc4) selects frame +0xc8 into 0xb7cf8c',
         any('0xb7cf8c' in o for a, m, o in v), v)

    # T34: wake blend and the row-0 sky node.
    w = dis(pe, 0x5ae2b0, 12)
    fact('T34 wake: level compared with 0x16 at 0x5ae2c2 (blend = (row != 22) + 2)',
         any(a == 0x5ae2c2 and '0x16' in o for a, m, o in w), w)
    tbl = struct.unpack('<10I', pe.read(0x5f8af8, 40))
    c2, c3 = dis(pe, tbl[2], 28), dis(pe, tbl[3], 28)

    def dest(case):
        ops = [o for a, m, o in case if m == 'push']
        return ops[ops.index('0x14') - 1] if '0x14' in ops else None
    fact('T34 blend 2 = SRCALPHA/INVSRCALPHA, blend 3 = SRCALPHA/ONE (dest %s, %s)'
         % (dest(c2), dest(c3)), dest(c2) == '6' and dest(c3) == '2', c2 + c3)
    nl = pe.read(0x684a0c, 15).split(b'\0')[0]
    st = struct.unpack('<I', pe.read(0x683fd8, 4))[0]
    fact('T34 row-0 node %r: hold %g s, hidden %g s, initial state %d (tied to 0x5b2d98, '
         '0x5b2d3f/0x5b2de9, 0x5b2ea7, 0x5b2dc9)'
         % (nl.decode(), f32(pe, 0x683fd0), f32(pe, 0x683fd4), st),
         nl == b'northernlights' and f32(pe, 0x683fd0) == 25.0
         and f32(pe, 0x683fd4) == 35.0 and st == 1 and used(0x5b2d98, 0x684a0c, 'push')
         and used(0x5b2d3f, 0x683fd0, 'mov') and used(0x5b2de9, 0x683fd0, 'mov')
         and used(0x5b2ea7, 0x683fd4, 'mov') and used(0x5b2dc9, 0x683fd8, 'mov'))
    only = refs(text, [0x683fd8, 0x950ec4, 0x949658])
    fact('T34 its state and timer are touched only in 0x5b2d36..0x5b2f5d (never reset)',
         not inside(only, [(0x5b2d36, 0x5b2f5d)]), only)

    # T30: row 6.
    cam = dis(pe, 0x4e18db, 12)
    # the fall-through path to the test: 0x4e170d..0x4e1747 (jne 0x4e18db) then 0x4e18db..
    span = [x for x in text if 0x4e170d <= x[0] <= 0x4e1747 or 0x4e18db <= x[0] <= 0x4e1902]
    src = [x for x in span if x[0] in (0x4e170d, 0x4e1723)]
    wr = [x for x in span if x[0] > 0x4e1723 and re.match(r'edi\b', x[2])
          and x[1] not in ('cmp', 'test', 'push')] + [x for x in span if x[1] == 'pop'
                                                       and x[2] == 'edi']
    jmp = dis(pe, 0x4e1747, 1)[0]
    fact('T30 0x4e1902: cmp edi, 6 with edi = [[0x71bff4] + 0x268] (0x4e170d, 0x4e1723), '
         'not rewritten on the path 0x4e1747 -> 0x4e18db -> 0x4e1902; duck threshold %g at 0x4e18ef' % f32(pe, 0x62e408),
         any(a == 0x4e1902 and o == 'edi, 6' for a, m, o in cam)
         and [x[2] for x in src] == ['ecx, dword ptr [0x71bff4]', 'edi, dword ptr [ecx + 0x268]']
         and jmp[1] == 'jne' and jmp[2] == '0x4e18db'
         and not wr and f32(pe, 0x62e408) == 0.75 and used(0x4e18ef, 0x62e408, 'fcomp'),
         src + wr + cam)

    if '--data' in argv:
        sys.path.insert(0, os.path.join(ROOT, 'tools'))
        import st2  # noqa: E402
        g = os.environ.get('KSPS_GAME') or "C:/Projs/KSPS/Kelly Slater's Pro Surfer"
        files, keys, over, nfl = 0, {}, 0, []
        for p in sorted(glob.glob(os.path.join(g, '**', '*.ST2'), recursive=True)):
            with st2.Stash(p) as s:
                for e in s.entries:
                    try:
                        n = e.name
                        n = n() if callable(n) else n
                    except Exception:
                        continue
                    if 'LENSFLARE.ENT' not in str(n).upper():
                        continue
                    files += 1
                    body = '\n'.join(l.split('//')[0] for l in
                                     s.read(e).decode('latin-1').split('\n'))
                    for k in ('speed', 'losfreq', 'farrange', 'nflares'):
                        keys[k] = keys.get(k, 0) + bool(re.search(r'^\s*%s\s' % k, body, re.M))
                    for c3 in re.findall(r'color\s+(\S+)\s+(\S+)\s+(\S+)', body):
                        over += sum(float(x) > 0.5 for x in c3)
                    nfl.append(len(re.findall(r'^\s*flare\s*$', body, re.M)))
        fact('data: %d LENSFLARE.ENT; files setting speed %d, losfreq %d, farrange %d, '
             'nflares %d; max flares %d; colour components > 0.5: %d'
             % (files, keys.get('speed', 0), keys.get('losfreq', 0), keys.get('farrange', 0),
                keys.get('nflares', 0), max(nfl or [0]), over), files > 0)

    os.makedirs(os.path.dirname(out), exist_ok=True)
    with open(out, 'w') as f:
        f.write('\n'.join(detail) + '\n')
    for r in results[:39]:
        print(r)
    nf = sum(r.startswith('FAIL') for r in results)
    print('%d facts, %d failed; detail in %s' % (len(results), nf, os.path.normpath(out)))
    return 1 if nf else 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
