"""Water surface detail: static checks for WATERSURF.md (read-only; no recordings).

usage: python watersurf.py [--out FILE]
Reads kspsOLD.exe (constants, shader templates, vertex declaration, blend table,
references) and the beach stashes in place (texture inventory, DXT1 statistics of
the bump frames and the cube map, BEACHDATA columns). Prints at most 40 lines;
the detail (game data included) goes to FILE, default
<worktree>/.superpowers/lane/watersurf.txt. Keep that file out of git.
"""
import os
import re
import struct
import sys

import capstone

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, '..', '..', '..'))   # tools/
sys.path.insert(0, os.path.join(HERE, '..', '..'))         # tools/compare
sys.path.insert(0, os.path.join(HERE, '..', 'wavemesh'))
sys.path.insert(0, os.path.join(HERE, '..', 'visuals'))
import dataroot  # noqa: E402
import st2  # noqa: E402
from pe import PE, exe_path  # noqa: E402
import beachcols  # noqa: E402

MD = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
DETAIL = []
RESULTS = []


def say(s=''):
    DETAIL.append(s)


def check(name, ok, info=''):
    RESULTS.append((name, bool(ok), info))
    say('[%s] %s %s' % ('PASS' if ok else 'FAIL', name, info))


def f32(u):
    return struct.unpack('<f', struct.pack('<I', u & 0xffffffff))[0]


def insns(pe, va, n=400, stop_ret=True):
    data = pe.read(va, n * 15) or b''
    out = []
    for i in MD.disasm(data, va):
        out.append(i)
        if stop_ret and i.mnemonic == 'ret':
            break
        if len(out) >= n:
            break
    return out


def refs(pe, addr):
    pat = struct.pack('<I', addr)
    hits, i = [], 0
    while True:
        i = pe.b.find(pat, i)
        if i < 0:
            return hits
        for name, sva, vsz, rsz, raw in pe.secs:
            if raw <= i < raw + rsz:
                hits.append((name, sva + i - raw))
        i += 1


def insn_at_ref(pe, ref_va):
    """The instruction whose memory operand is the 4 bytes at ref_va (tries 1..7 bytes back)."""
    want = '0x%x' % struct.unpack('<I', pe.read(ref_va, 4))[0]
    for back in range(1, 8):
        for i in MD.disasm(pe.read(ref_va - back, 16) or b'', ref_va - back):
            if i.address + i.size >= ref_va + 4 and '[' + want + ']' in i.op_str:
                return i
            break
    return None


# ---------------------------------------------------------------- exe facts
def exe_checks(pe):
    say('== exe: toggles (static values)')
    tog = {0x6845c4: ('DrawBumpMap', 1), 0x6845d0: ('DrawFoamPass', 1), 0x6845d8: ('DrawNearFar', 1),
           0x6845e4: ('DrawSpecularPass', 0), 0x6845e8: ('wtc base (no menu)', 1),
           0x6845ec: ('animated wtcnormal (no menu)', 1), 0x68457c: ('BilinearFilter', 1),
           0x684624: ('shadow silhouette pass', 1), 0x684628: ('shadow inner clear black', 1)}
    ok = True
    for a, (n, want) in sorted(tog.items()):
        v = struct.unpack('<i', pe.read(a, 4))[0]
        say('  %08x %-28s %d' % (a, n, v))
        ok &= v == want
    check('toggles', ok, '(DrawSpecularPass 0, the rest 1)')

    # bump distance fade constant c[R] = 0x6d117c..88, static initialiser at 0x4a7ab0
    say('== exe: c[R] (CV_BUMPSCALE register) static initialiser 0x4a7ab0')
    vals = {}
    for i in insns(pe, 0x4a7ab0, 8):
        m = re.match(r'dword ptr \[(0x[0-9a-f]+)\], (0x[0-9a-f]+|0)$', i.op_str)
        if i.mnemonic == 'mov' and m:
            vals[int(m.group(1), 16)] = f32(int(m.group(2), 16))
    c = [vals.get(0x6d117c + 4 * k) for k in range(4)]
    say('  c[R] = (%s)' % ', '.join('%g' % x for x in c))
    tbl = [r[1] for r in refs(pe, 0x4a7aa0) if r[0] == '.data']
    say('  thunk 0x4a7aa0 listed in .data at %s (static initialiser table)' % ['%x' % t for t in tbl])
    check('bump fade constants', c == [0.0, f32(0xbe19999a), 30.0, 0.5] and tbl,
          'c[R]=(0,-0.15,30,BumpScale): fade = clamp(30/d - 0.15, 0, 1)')
    other = []
    for a in (0x6d117c, 0x6d1180, 0x6d1184):
        for sec, va in refs(pe, a):
            if not (0x4a7ab0 <= va < 0x4a7ad8) and va != 0x4a847c:
                other.append('%x@%x' % (a, va))
    check('no other writer of c[R].xyz', not other, ' '.join(other))

    # c[0], c[1] from FUN_00600ce0 (stack locals stored as immediates)
    say('== exe: FUN_00600ce0 immediates (c[0], c[1])')
    imms = []
    for i in insns(pe, 0x600ce0, 400, stop_ret=True):
        m = re.match(r'dword ptr \[esp \+ 0x[0-9a-f]+\], (0x[0-9a-f]+|0)$', i.op_str)
        if i.mnemonic == 'mov' and m:
            imms.append(int(m.group(1), 16))
    say('  stores: %s' % ' '.join('%08x' % x for x in imms))
    have = set(imms)
    check('c[0]=(0,0.5,1,2), c[1].z=0.25', {0x3f000000, 0x3f800000, 0x40000000, 0x3e800000} <= have,
          '(oD1.rgb = 1; projector weight scale 0.25)')

    # vertex declaration
    say('== exe: vertex declaration 0x632f58')
    toks = struct.unpack('<10I', pe.read(0x632f58, 40))
    tname = {0: 'FLOAT1', 1: 'FLOAT2', 2: 'FLOAT3', 3: 'FLOAT4', 4: 'D3DCOLOR'}
    regs, dw = [], 0
    for t in toks:
        if t == 0xffffffff:
            break
        if t >> 29 == 1:
            say('  STREAM %d' % (t & 0xf))
            continue
        if t >> 29 == 2:
            ty = (t >> 16) & 0xf
            n = {0: 1, 1: 2, 2: 3, 3: 4, 4: 1}[ty]
            say('  v%d %-8s dwords %d..%d' % (t & 0x1f, tname[ty], dw, dw + n - 1))
            regs.append((t & 0x1f, dw, n))
            dw += n
    check('vertex declaration', regs == [(0, 0, 3), (1, 3, 1), (2, 4, 3), (3, 7, 2), (4, 9, 3),
                                         (5, 12, 3), (6, 15, 3), (7, 18, 1)] and dw == 19,
          'v5 = stored dwords 12..14 = row tangent, v6 = 15..17 = normal, v7 = foam')

    # shader templates
    say('== exe: shader templates')
    tmpl = {}
    for a in (0x666f78, 0x667458, 0x66755c, 0x667588, 0x6676b8, 0x667700):
        s = pe.read(a, 3000).split(b'\0')[0].decode('latin-1')
        tmpl[a] = s
        say('-- %x' % a)
        for ln in s.splitlines():
            if ln and not ln.startswith(';'):
                say('   ' + ln)
    bump = tmpl[0x666f78]
    check('bump VS uses v5 for both basis columns',
          bump.count('mul r2, v5, c[%d].w') == 1 and bump.count('mul r3, v5, c[%d].w') == 1,
          '(perturbation = (n.x+n.y)*s*T + n.z*N)')
    check('PS B adds the cube sample', 'mul r0, 1-v1.a, t3' in tmpl[0x667700]
          and 'add r0, r0, v0' in tmpl[0x667700])
    check('PS A lerps foam over projector', 'lrp r0, v1.a, t1, r0' in tmpl[0x6676b8])

    # specular registers unused by the two vertex shaders: list the globals each
    # fragment builder passes to sprintf, and compare with the specular-only ones
    say('== exe: registers passed to the shader fragment builders')
    used = set()
    for fn in (0x4a7bf0, 0x4a7c50, 0x4a7ca0, 0x4a7d20, 0x4a7da0, 0x4a7df0):
        got = set()
        for i in insns(pe, fn, 80):
            for m in re.finditer(r'\[(0x[0-9a-f]{6})\]', i.op_str):
                got.add(int(m.group(1), 16))
            m = re.match(r'(0x[0-9a-f]{6})$', i.op_str)
            if i.mnemonic == 'push' and m:
                got.add(int(m.group(1), 16))
        used |= got
        say('  %x: %s' % (fn, ' '.join('%x' % g for g in sorted(got))))
    spec = {0x6bfe24: 'spec falloff', 0x6bfe10: 'spec (R+14)', 0x6bfa98: 'ColorSpecular',
            0x6bf94c: '-view dir (R+6)'}
    hit = [spec[s] for s in spec if s in used]
    check('specular registers unused by VS0/VS1', not hit, ','.join(hit))

    # blend mode table
    say('== exe: blend modes (FUN_005f8860 jump table 0x5f8af8)')
    rs = {0xf: 'ALPHATEST', 0x1b: 'ALPHABLEND', 0xab: 'BLENDOP', 0x13: 'SRCBLEND', 0x14: 'DESTBLEND',
          0x19: 'ALPHAFUNC', 0x18: 'ALPHAREF', 0xe: 'ZWRITE'}
    table = struct.unpack('<10I', pe.read(0x5f8af8, 40))
    modes = {}
    for mode, tgt in enumerate(table):
        va, pushes, states, seen = tgt, [], [], 0
        while seen < 80:
            got = insns(pe, va, 1, stop_ret=False)
            if not got:
                break
            i = got[0]
            seen += 1
            if i.mnemonic == 'push':
                try:
                    pushes.append(int(i.op_str, 0))
                except ValueError:
                    pushes.append(None)
            if i.mnemonic == 'call' and '0xc8' in i.op_str:
                # stack: value, state, device (pushed last)
                if len(pushes) >= 3:
                    st, val = pushes[-2], pushes[-3]
                    states.append('%s=%s' % (rs.get(st, hex(st or 0)), val))
                    pushes = pushes[:-3]
            if i.mnemonic == 'jmp':
                va = int(i.op_str, 0)
                continue
            if i.mnemonic == 'ret':
                break
            va = i.address + i.size
        modes[mode] = states
        say('  mode %d: %s' % (mode, ' '.join(states)))
    m2 = modes[2]
    check('blend mode 2 = SRCALPHA/INVSRCALPHA', 'SRCBLEND=5' in m2 and 'DESTBLEND=6' in m2
          and 'ALPHABLEND=1' in m2, ' '.join(m2))

    # silhouette colour: 0x952b90 has no writer
    say('== exe: silhouette grey 0x952b90')
    bad = []
    for sec, va in refs(pe, 0x952b90):
        i = insn_at_ref(pe, va)
        txt = '%x %s %s' % (i.address, i.mnemonic, i.op_str) if i else '%x ?' % va
        say('  ' + txt)
        if i is None or not (i.mnemonic == 'mov' and i.op_str.split(',')[1].strip().startswith('dword ptr [0x952b90]')):
            bad.append(txt)
    check('0x952b90 only read (bss 0): silhouette rgb = 0', not bad and pe.read(0x952b90, 4) is None,
          ' '.join(bad))

    # vtable slot after FUN_00420ef0 is FUN_00421550 (ret 0x14) in every entity vtable
    say('== exe: entity vtables holding FUN_00420ef0')
    nxt = []
    for sec, va in refs(pe, 0x420ef0):
        if sec == '.rdata':
            nxt.append(struct.unpack('<I', pe.read(va + 4, 4))[0])
    rets = [i for i in insns(pe, 0x421550, 300) if i.mnemonic == 'ret']
    say('  %d vtables; next slot: %s; FUN_00421550 returns %s' % (
        len(nxt), sorted(set('%x' % n for n in nxt)), rets[-1].op_str if rets else '?'))
    check('shadow draw method FUN_00421550 (5 args)', nxt and set(nxt) == {0x421550}
          and rets and rets[-1].op_str == '0x14', '%d vtables' % len(nxt))

    # IFL rate
    say('== exe: IFL frame rate')
    v = f32(struct.unpack('<I', pe.read(0x69c5f0, 4))[0])
    push15 = any(i.mnemonic == 'push' and i.op_str == '0x41700000' for i in insns(pe, 0x5c4d50, 12, False))
    say('  0x69c5f0 static = %g; FUN_005c4b10 pushes 15.0 before FUN_005f7df0: %s' % (v, push15))
    check('IFL rate 30 default, 15 with CubeEnv+wtcnormal', v == 30.0 and push15)


# ---------------------------------------------------------------- game data
def dxt1(block_bytes, w, h):
    px = [[(0, 0, 0)] * w for _ in range(h)]
    o = 0
    for by in range(0, h, 4):
        for bx in range(0, w, 4):
            c0, c1, bits = struct.unpack_from('<HHI', block_bytes, o)
            o += 8

            def rgb(c):
                return (((c >> 11) & 31) * 255 // 31, ((c >> 5) & 63) * 255 // 63, (c & 31) * 255 // 31)
            a, b = rgb(c0), rgb(c1)
            if c0 > c1:
                pal = [a, b, tuple((2 * x + y) // 3 for x, y in zip(a, b)), tuple((x + 2 * y) // 3 for x, y in zip(a, b))]
            else:
                pal = [a, b, tuple((x + y) // 2 for x, y in zip(a, b)), (0, 0, 0)]
            for k in range(16):
                px[by + k // 4][bx + k % 4] = pal[(bits >> (2 * k)) & 3]
    return px


def normal_stats(tag, nd):
    h, w = struct.unpack_from('<II', nd, 12)
    px = dxt1(nd[128:], w, h)
    s = [0.0, 0.0, 0.0]
    tilt = []
    for row in px:
        for r, g, b in row:
            n = (2 * r / 255 - 1, 2 * g / 255 - 1, 2 * b / 255 - 1)
            s = [s[k] + n[k] for k in range(3)]
            tilt.append((n[0] + n[1]) / n[2] if n[2] > 0.05 else 0.0)
    cnt = w * h
    mean = [x / cnt for x in s]
    tilt.sort()
    rms = (sum(t * t for t in tilt) / cnt) ** 0.5
    say('  %s %dx%d mean n = (%.3f, %.3f, %.3f); (n.x+n.y)/n.z rms %.3f, 5%%..95%% %.3f..%.3f' % (
        tag, w, h, *mean, rms, tilt[cnt // 20], tilt[cnt * 19 // 20]))
    return mean


def cube_stats(tag, cd):
    h, w = struct.unpack_from('<II', cd, 12)
    face = w * h // 2
    say('  %s (faces +X -X +Y -Y +Z -Z): max / p99 / mean luminance' % tag)
    for f in range(6):
        px = dxt1(cd[128 + f * face:128 + (f + 1) * face], w, h)
        lum = sorted((0.299 * r + 0.587 * g + 0.114 * b) / 255 for row in px for r, g, b in row)
        say('    face %d: %.2f / %.2f / %.2f' % (f, lum[-1], lum[len(lum) * 99 // 100], sum(lum) / len(lum)))


def data_checks():
    game = dataroot.game()
    bdir = os.path.join(game, 'Data', 'BEACHES')
    say('== stash inventory: frames present / listed by the IFL (prefix of the frame names)')
    inv_ok = True
    nmaps, cubes = {}, {}
    for fn in sorted(os.listdir(bdir)):
        if not fn.upper().endswith('.ST2'):
            continue
        beach = fn[:-4].upper()
        with st2.Stash(os.path.join(bdir, fn)) as st:
            names = set(e.name.upper() for e in st.entries)

            def ifl(n):
                e = st.find(n)
                if e is None:
                    return None
                return [l.strip() for l in st.read(e).decode('latin-1').splitlines() if l.strip()]

            def present(lst):
                return sum(1 for t in lst if t.upper().rsplit('.', 1)[0] + '.DDS' in names)
            wl, fl = ifl('WTCNORMAL.IFL'), ifl('FOME.IFL')
            wp = present(wl) if wl else 0
            fp = present(fl) if fl else 0
            say('  %-9s wtcnormal %3s/%-3s %-11s FomE %2s/%-2s CUBEENV %s BW_FOAM %s' % (
                beach, wp, len(wl) if wl else '-', wl[0][:10] if wl else '-', fp, len(fl) if fl else '-',
                'CUBEENV.DDS' in names, 'BW_FOAM.DDS' in names))
            inv_ok &= bool(wl) and wp == len(wl) and (not fl or fp == len(fl)) and 'CUBEENV.DDS' in names
            if beach in ('TEAHUPOO', 'JAWS') and wl:
                nmaps[beach] = st.read(st.find(wl[0].upper().rsplit('.', 1)[0] + '.DDS'))
            if beach in ('TEAHUPOO', 'SEBASTIA', 'PIPELINE'):
                cubes[beach] = st.read(st.find('CUBEENV.DDS'))
    check('every beach: wtcnormal IFL complete, FomE complete if listed, CUBEENV present', inv_ok)
    say('== bump frame 0 statistics (n = 2*rgb/255 - 1)')
    ok = True
    for k, nd in sorted(nmaps.items()):
        ok &= normal_stats(k, nd)[2] > 0.5
    check('bump frames are normal maps (mean n.z > 0.5)', ok and nmaps)
    say('== CUBEENV brightness')
    for k, cd in sorted(cubes.items()):
        cube_stats(k, cd)
    say('== BEACHDATA 46 BumpScale, 53..56 BumpFalloff, 61 ColorSpecular, 62..66 spec/sun')
    for r in beachcols.rows()[:40]:
        say('  %-12s %s' % (r[2][:12], ' '.join('%9s' % r[c][:9] for c in [46, 53, 54, 55, 56, 61, 62, 63, 64, 65, 66])))


def main(argv):
    out = os.path.join(dataroot.REPO, '.superpowers', 'lane', 'watersurf.txt')
    if '--out' in argv:
        out = argv[argv.index('--out') + 1]
    pe = PE(exe_path())
    exe_checks(pe)
    data_checks()
    os.makedirs(os.path.dirname(out), exist_ok=True)
    with open(out, 'w') as f:
        f.write('\n'.join(DETAIL) + '\n')
    for n, ok, info in RESULTS:
        print('%s %s %s' % ('PASS' if ok else 'FAIL', n, info[:90]))
    bad = sum(1 for r in RESULTS if not r[1])
    print('RESULT: %s (%d checks, %d failed); detail %s' % ('PASS' if not bad else 'FAIL', len(RESULTS), bad, out))
    return 1 if bad else 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
