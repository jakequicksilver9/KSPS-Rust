"""Per-beach sky, distance and light table, read in place from the beach stashes.

usage: python skytable.py [BEACH ...]   (default: every Data/BEACHES/*.ST2)
Prints at most 40 lines; the full table goes to .superpowers/lane/skytable.txt.

For each beach:
  - TER region ambient (+ BEACHDATA col 84 / 256 is added in game, FUN_0055cc20)
  - SCN lights: type, colour (directional colour is scaled by BEACHDATA col 86
    in game, FUN_0051cda0), and the third column of the node's 3x4 matrix
  - every mesh placed by the SCN or the TER whose extent is > 2500 units or
    whose texture name contains sky/cloud/star/haze/galaxy: bounds, texture,
    material flags, blend mode (+0x38), uv scroll (+0xd8, +0xdc)
  - CUBEENV.DDS / SKY.DDS / FOG.DDS header
"""
import glob
import os
import re
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, '..', '..', '..'))
sys.path.insert(0, os.path.join(HERE, '..', '..'))
import st2  # noqa: E402
import xbmesh  # noqa: E402
import dataroot  # noqa: E402
from stashcat import dds_summary  # noqa: E402

SKYWORDS = ('sky', 'cloud', 'star', 'haze', 'galaxy', 'nebul', 'earth', 'fog')


def toks(text):
    return re.findall(r'"[^"]*"|\S+', text)


def scn_entities(text):
    """(entity name, type name, matrix, light dict or None, status)."""
    t = toks(text)
    out = []
    i = 0
    while i < len(t):
        if t[i] == 'entity' and i + 2 < len(t):
            name, kind = t[i + 1].strip('"'), t[i + 2].strip('"')
            j = i + 3
            m = None
            light = None
            status = None
            while j < len(t) and t[j] != 'entity':
                if t[j] == 'po':
                    m = [float(x) for x in t[j + 1:j + 13]]
                elif t[j] == 'light':
                    light = {}
                elif light is not None and t[j] in ('type', 'flags'):
                    light[t[j]] = t[j + 1]
                elif light is not None and t[j] in ('color', 'addcolor'):
                    light[t[j]] = [float(x) for x in t[j + 1:j + 5]]
                elif t[j] == 'status':
                    status = t[j + 1]
                j += 1
            out.append((name, kind, m, light, status))
            i = j
        else:
            i += 1
    return out


def mesh_lines(st, meshname):
    e = st.find(meshname.upper() + '.XBMESH')
    if e is None:
        return []
    b = st.read(e)
    mf = xbmesh.MeshFile(b)
    out = []
    for m in mf.meshes:
        for s in m.sections:
            g = mf.geometry(s)
            mat = mf.material(s)
            names = [t.name for t in mat.used_textures]
            vs = set(i for tri in mf.triangles(s) for i in tri)
            if not vs:
                continue
            ps = [mf.vertex(g, m.vertex_stride, i)[0] for i in vs]
            lo = [min(p[k] for p in ps) for k in range(3)]
            hi = [max(p[k] for p in ps) for k in range(3)]
            ext = max(max(abs(lo[0]), abs(hi[0])), max(abs(lo[2]), abs(hi[2])))
            if ext < 2500 and not any(w in n.lower() for n in names for w in SKYWORDS):
                continue
            mo = s.material_offset
            blend = struct.unpack_from('<i', b, mo + 0x38)[0]
            scroll = struct.unpack_from('<2f', b, mo + 0xd8)
            out.append('    mesh %-16s %-14s ext=%5.0f y=%5.0f..%5.0f mat=%08x blend=%d scroll=(%g,%g)'
                       % (m.name[:16], ','.join(names)[:14], ext, lo[1], hi[1], mat.flags, blend,
                          *scroll))
    return out


def beach(path):
    lines = ['== %s' % os.path.basename(path)[:-4]]
    with st2.Stash(path) as st:
        names = {e.name for e in st.entries}
        scn = [n for n in names if n.endswith('.SCN')]
        ter = [n for n in names if n.endswith('.TER')]
        meshes = []
        if ter:
            tt = st.read(st.find(ter[0])).decode('latin-1')
            tk = toks(tt)
            for k, w in enumerate(tk):
                if w == 'ambient':
                    lines.append('  ambient %s' % ' '.join(tk[k + 1:k + 4]))
                if w == 'meshfile':
                    meshes.append(tk[k + 1].strip('"'))
        if scn:
            for name, kind, m, light, status in scn_entities(st.read(st.find(scn[0])).decode('latin-1')):
                if light is not None:
                    z = (m[2], m[6], m[10]) if m else None
                    lines.append('  light %-10s type=%s colour=%s zcol=%s' % (
                        name[:10], light.get('type'), ' '.join('%.3f' % c for c in light.get('color', [])[:3]),
                        ' '.join('%.3f' % c for c in z) if z else '-'))
                else:
                    ent = st.find(kind.upper() + '.ENT')
                    if ent is not None:
                        et = toks(st.read(ent).decode('latin-1'))
                        for k, w in enumerate(et):
                            if w == 'meshfile':
                                meshes.append(et[k + 1].strip('"'))
        for mn in meshes:
            mn = re.sub(r'000(R?)$', r'\1', mn)
            lines += mesh_lines(st, mn)
        for tex in ('CUBEENV.DDS', 'SKY.DDS', 'FOG.DDS', 'HAZE.DDS'):
            e = st.find(tex)
            if e is not None:
                lines.append('  %-11s %s' % (tex, dds_summary(st.read(e))))
    return lines


def main(argv):
    if argv:
        paths = [os.path.join(dataroot.game(), 'Data', 'BEACHES', a.upper() + '.ST2') for a in argv]
    else:
        paths = sorted(glob.glob(os.path.join(dataroot.game(), 'Data', 'BEACHES', '*.ST2')))
    allines = []
    for p in paths:
        allines += beach(p)
    lane = os.path.join(HERE, '..', '..', '..', '..', '.superpowers', 'lane')
    os.makedirs(lane, exist_ok=True)
    open(os.path.join(lane, 'skytable.txt'), 'w').write('\n'.join(allines) + '\n')
    for ln in allines[:40]:
        print(ln)
    if len(allines) > 40:
        print('... %d more lines in .superpowers/lane/skytable.txt' % (len(allines) - 40))


if __name__ == '__main__':
    main(sys.argv[1:])
