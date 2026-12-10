"""Print text assets, or a DDS header summary, from a game .ST2 (read in place).

usage: python stashcat.py BEACH NAME [NAME...]   BEACH = stem under Data/BEACHES
       (e.g. TEAHUPOO) or a path to any .ST2; NAME as the stash lists it.
Nothing is written; output is for reading only (keep it out of tracked files).
"""
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, '..', '..', '..'))   # tools/
sys.path.insert(0, os.path.join(HERE, '..', '..'))         # tools/compare
import st2  # noqa: E402
import xbmesh  # noqa: E402
import dataroot  # noqa: E402


def stash_path(arg):
    if os.path.exists(arg):
        return arg
    return os.path.join(dataroot.game(), 'Data', 'BEACHES', arg.upper() + '.ST2')


def dds_summary(b):
    if b[:4] != b'DDS ':
        return 'not DDS (%d bytes)' % len(b)
    h, w = struct.unpack_from('<II', b, 12)
    mips = struct.unpack_from('<I', b, 28)[0]
    pf_flags, fourcc, bits = struct.unpack_from('<I4sI', b, 80)
    caps2 = struct.unpack_from('<I', b, 112)[0]
    return 'DDS %dx%d mips=%d fourcc=%s bits=%d cubemap=%s size=%d' % (
        w, h, mips, fourcc if pf_flags & 4 else b'-', bits, bool(caps2 & 0x200), len(b))


def mesh_summary(b):
    """Bounds, vertex-colour range, uv range and textures of every section."""
    mf = xbmesh.MeshFile(b)
    out = []
    for m in mf.meshes:
        for s in m.sections:
            g = mf.geometry(s)
            mat = mf.material(s)
            mo = s.material_offset
            blend, bparam = struct.unpack_from('<iI', b, mo + 0x38)
            scroll = struct.unpack_from('<2f', b, mo + 0xd8)
            vs = set(i for t in mf.triangles(s) for i in t)
            ps = [mf.vertex(g, m.vertex_stride, i) for i in vs]
            if not ps:
                continue
            lo = [min(p[0][k] for p in ps) for k in range(3)]
            hi = [max(p[0][k] for p in ps) for k in range(3)]
            r = max((p[0][0] ** 2 + p[0][2] ** 2) ** 0.5 for p in ps)
            uv = [min(p[2][0] for p in ps), max(p[2][0] for p in ps),
                  min(p[2][1] for p in ps), max(p[2][1] for p in ps)]
            cols = sorted(set('%08x' % p[3] for p in ps))
            out.append('\n  %s sec%d mat=%08x tex=%s verts=%d lo=(%.0f,%.0f,%.0f) hi=(%.0f,%.0f,%.0f) '
                       'rxz=%.0f uv=(%.2f..%.2f, %.2f..%.2f) colours=%d %s blend=%d/%x scroll=(%g,%g)' % (
                           m.name, s.index, mat.flags, [t.name for t in mat.used_textures],
                           len(vs), *lo, *hi, r, *uv, len(cols), ' '.join(cols[:3] + (['..', cols[-1]] if len(cols) > 3 else [])), blend, bparam, *scroll))
    return ''.join(out)


def main(argv):
    path = stash_path(argv[0])
    with st2.Stash(path) as st:
        for name in argv[1:]:
            e = st.find(name)
            if e is None:
                print('== %s: not found' % name)
                continue
            b = st.read(e)
            if name.upper().endswith('.XBMESH'):
                print('== %s: %s' % (name, mesh_summary(b)))
            elif name.upper().endswith('.DDS'):
                print('== %s: %s' % (name, dds_summary(b)))
            else:
                print('== %s (%d bytes)' % (name, len(b)))
                print(b.decode('latin-1')[:6000])


if __name__ == '__main__':
    main(sys.argv[1:])
