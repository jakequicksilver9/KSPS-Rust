"""XBMESH (NGL mesh) reader, validator and OBJ exporter.

Format recovered from `kspsOLD.exe` (SHA-256 0e454e45...f5c6d) by static
analysis only -- see docs/xbmesh-format.md for the evidence trail.

An XBMESH file is not a serialised stream: the engine reads it into memory
whole and walks it fixing up embedded file-relative offsets into pointers
(nglLoadMeshFile at 0x5fce70). The file *is* the in-memory struct, so every
"offset" below is a byte offset from the start of the file.

Usage:
    python xbmesh.py info   <file.xbmesh> [...]      # header + per-mesh summary
    python xbmesh.py list   <file.xbmesh>            # sections and materials
    python xbmesh.py obj    <file.xbmesh> <out.obj>  # export geometry
    python xbmesh.py verify <data-root>              # corpus-wide check, .ST2 aware
"""

import math
import os
import struct
import sys

MAGIC = b"XBXM"
VERSION = 0x305          # the only value nglLoadMeshFile accepts (DAT_0069c5f4)
HEADER_SIZE = 0x20
MESH_HEADER_SIZE = 0x60
BONE_SIZE = 0x40         # 4x4 float matrix
SECTION_SIZE = 0x54
GEOM_SIZE = 0x28
MATERIAL_SIZE = 0xE0
NAME_SIZE = 0x20

# Vertex slots. Identical for both strides apart from the trailing skin fields.
V_POSITION = 0x00        # float3
V_COLOR = 0x0C           # u32, D3DCOLOR (alpha in the high byte)
V_NORMAL = 0x10          # u32, Xbox NORMPACKED3
V_UV0 = 0x14             # float2
V_RESERVED = 0x1C        # 8 bytes, zero in every shipped vertex
V_BONES = 0x24           # stride-44 only: 3 palette indices, one per byte
V_WEIGHTS = 0x28         # stride-44 only: 3 u8 weights, summing to ~255
STRIDE_STATIC = 36
STRIDE_SKINNED = 44

# Material flags: bit (0x10 << i) means texture slot i is used.
MAT_SLOT_OFFSETS = (0x18, 0x40, 0x68, 0x90)

# Mesh flag bits we can name from the engine's own use of them.
MESH_FIXED_UP = 0x100000     # set by the loader once pointers are resolved
MESH_SCRATCH = 0x400000      # selects the alternate draw path; unused on PC


def unpack_normal(word):
    """Decode an Xbox NORMPACKED3 normal: x:11, y:11, z:10, signed-normalised."""
    x, y, z = word & 0x7FF, (word >> 11) & 0x7FF, (word >> 22) & 0x3FF
    if x >= 0x400:
        x -= 0x800
    if y >= 0x400:
        y -= 0x800
    if z >= 0x200:
        z -= 0x400
    return (x / 1023.0, y / 1023.0, z / 511.0)


def pack_normal(n):
    """Encode a unit normal as NORMPACKED3. Inverse of unpack_normal()."""
    x = max(-0x400, min(0x3FF, int(round(n[0] * 1023.0))))
    y = max(-0x400, min(0x3FF, int(round(n[1] * 1023.0))))
    z = max(-0x200, min(0x1FF, int(round(n[2] * 511.0))))
    return (x & 0x7FF) | ((y & 0x7FF) << 11) | ((z & 0x3FF) << 22)


def _u32(buf, off):
    return struct.unpack_from("<I", buf, off)[0]


def _name(buf, off):
    return buf[off:off + NAME_SIZE].split(b"\0")[0].decode("latin1")


class Texture:
    """One 40-byte texture reference inside a material."""

    __slots__ = ("slot", "used", "name", "field20", "field24")

    def __init__(self, buf, off, slot, used):
        self.slot = slot
        self.used = used
        self.name = _name(buf, off)
        self.field20 = _u32(buf, off + 0x20)
        self.field24 = _u32(buf, off + 0x24)

    def __repr__(self):
        return "<Texture %d %r%s>" % (self.slot, self.name,
                                      "" if self.used else " unused")


class Material:
    """A 224-byte material record. Slots are resolved by nglLoadTexture."""

    __slots__ = ("offset", "flags", "textures")

    def __init__(self, buf, off):
        self.offset = off
        self.flags = _u32(buf, off)
        self.textures = [
            Texture(buf, off + so, i, bool(self.flags & (0x10 << i)))
            for i, so in enumerate(MAT_SLOT_OFFSETS)
        ]

    @property
    def used_textures(self):
        return [t for t in self.textures if t.used]

    def __repr__(self):
        return "<Material flags=%08x %s>" % (
            self.flags, [t.name for t in self.used_textures])


class Geometry:
    """A 40-byte vertex/index buffer descriptor, shared between sections."""

    __slots__ = ("offset", "kind", "vertex_offset", "vertex_count",
                 "index_offset", "index_count")

    def __init__(self, buf, off, kind):
        self.offset = off
        self.kind = kind                      # "skinned" or "static"
        self.vertex_offset = _u32(buf, off + 0x00)
        self.vertex_count = _u32(buf, off + 0x10)
        self.index_offset = _u32(buf, off + 0x14)
        self.index_count = _u32(buf, off + 0x24)

    def __repr__(self):
        return "<Geometry %s %d verts @%d, %d indices @%d>" % (
            self.kind, self.vertex_count, self.vertex_offset,
            self.index_count, self.index_offset)


class Section:
    """An 84-byte draw batch: one material over a slice of the index buffer.

    The engine draws it as DrawIndexedPrimitive(TRIANGLESTRIP, 0, vertex_count,
    first_index, index_count - 2) -- see the submit path at 0x5fa6d0.
    """

    __slots__ = ("index", "geometry_offset", "first_index", "index_count",
                 "material_offset", "radius", "center", "center_w",
                 "palette_size", "palette_offset", "_buf")

    def __init__(self, buf, off, index):
        self._buf = buf
        self.index = index
        self.geometry_offset = _u32(buf, off + 0x00)
        self.first_index = _u32(buf, off + 0x04)
        self.index_count = _u32(buf, off + 0x08)
        self.material_offset = _u32(buf, off + 0x0C)
        # Bounding sphere, radius first: conservative over the section's own
        # vertices in all 1938 shipped sections.
        self.radius = struct.unpack_from("<f", buf, off + 0x10)[0]
        self.center = struct.unpack_from("<3f", buf, off + 0x14)
        self.center_w = struct.unpack_from("<f", buf, off + 0x20)[0]
        # The bone palette: a vertex stores indices into this table, and the
        # table maps them to indices into the mesh's bone array (0x5fcb30).
        self.palette_size = _u32(buf, off + 0x24)
        self.palette_offset = _u32(buf, off + 0x28)

    @property
    def palette(self):
        """The section's bone palette, as indices into the mesh bone array."""
        if not self.palette_size or not self.palette_offset:
            return ()
        return struct.unpack_from("<%dH" % self.palette_size, self._buf,
                                  self.palette_offset)

    @property
    def triangle_count(self):
        return max(0, self.index_count - 2)

    def __repr__(self):
        return "<Section %d indices %d..%d>" % (
            self.index, self.first_index, self.first_index + self.index_count)


class Mesh:
    """One mesh inside the file. Variable length; `size` is the stride."""

    __slots__ = ("offset", "flags", "size", "name", "center", "center_w",
                 "radius", "bone_count", "bone_offset",
                 "section_offset", "sections", "vertex_stride", "_buf")

    def __init__(self, buf, off):
        self._buf = buf
        self.offset = off
        self.flags = _u32(buf, off + 0x00)
        self.size = _u32(buf, off + 0x0C)
        self.name = _name(buf, off + 0x10)
        # Bounding sphere over the whole mesh, centre first this time.
        self.center = struct.unpack_from("<3f", buf, off + 0x30)
        self.center_w = struct.unpack_from("<f", buf, off + 0x3C)[0]
        self.radius = struct.unpack_from("<f", buf, off + 0x40)[0]
        self.bone_count = _u32(buf, off + 0x4C)
        self.bone_offset = _u32(buf, off + 0x50)
        count = _u32(buf, off + 0x54)
        self.section_offset = _u32(buf, off + 0x58)
        self.vertex_stride = _u32(buf, off + 0x5C)
        self.sections = [Section(buf, self.section_offset + i * SECTION_SIZE, i)
                         for i in range(count)]

    @property
    def skinned(self):
        return self.bone_count > 0

    def bone(self, i):
        """Bone i's 4x4 matrix, as the 16 floats stored in the file."""
        return struct.unpack_from("<16f", self._buf, self.bone_offset + i * BONE_SIZE)

    def __repr__(self):
        return "<Mesh %r %d sections, %d bones, stride %d>" % (
            self.name, len(self.sections), self.bone_count, self.vertex_stride)


class MeshFile:
    """A parsed .XBMESH file."""

    def __init__(self, data, path="<memory>"):
        self.path = path
        self.data = data
        if data[:4] != MAGIC:
            raise ValueError("not an XBMESH file (magic %r)" % data[:4])
        (self.version, mesh_count, skinned_count, static_count,
         skinned_offset, static_offset,
         self.reserved) = struct.unpack_from("<7I", data, 4)
        self.geometries = {}
        for kind, count, base in (("skinned", skinned_count, skinned_offset),
                                  ("static", static_count, static_offset)):
            for i in range(count):
                g = Geometry(data, base + i * GEOM_SIZE, kind)
                self.geometries[g.offset] = g
        self.meshes = []
        off = HEADER_SIZE
        for _ in range(mesh_count):
            m = Mesh(data, off)
            self.meshes.append(m)
            off += m.size
        self.meshes_end = off
        self.geometry_base = skinned_offset

    @classmethod
    def open(cls, path):
        with open(path, "rb") as f:
            return cls(f.read(), path)

    @property
    def loadable(self):
        """Whether the shipped engine would accept this file's version."""
        return self.version == VERSION

    def geometry(self, section):
        return self.geometries.get(section.geometry_offset)

    def material(self, section):
        return Material(self.data, section.material_offset)

    def indices(self, geom):
        return struct.unpack_from("<%dH" % geom.index_count, self.data,
                                  geom.index_offset)

    def vertex(self, geom, stride, i):
        """Return (position, normal, uv, color) for vertex i of `geom`."""
        base = geom.vertex_offset + i * stride
        pos = struct.unpack_from("<3f", self.data, base + V_POSITION)
        nrm = unpack_normal(_u32(self.data, base + V_NORMAL))
        uv = struct.unpack_from("<2f", self.data, base + V_UV0)
        col = _u32(self.data, base + V_COLOR)
        return pos, nrm, uv, col

    def skin(self, geom, stride, i):
        """Return ((bone, weight), ...) for vertex i: up to three influences.

        Bones are palette indices -- resolve them through the owning section's
        `palette`. Weights are the stored bytes, out of 255.
        """
        if stride != STRIDE_SKINNED:
            return ()
        base = geom.vertex_offset + i * stride
        bones = _u32(self.data, base + V_BONES)
        weights = _u32(self.data, base + V_WEIGHTS)
        out = []
        for k in range(3):
            w = (weights >> (8 * k)) & 0xFF
            if w:
                out.append(((bones >> (8 * k)) & 0xFF, w))
        return tuple(out)

    def triangles(self, section):
        """Yield (a, b, c) vertex indices, unstripping and dropping degenerates.

        Sections are triangle strips (primitive type 5) stitched together with
        degenerate triangles, so a repeated index means "no triangle here".
        """
        geom = self.geometry(section)
        idx = self.indices(geom)
        first = section.first_index
        for k in range(section.index_count - 2):
            a, b, c = idx[first + k], idx[first + k + 1], idx[first + k + 2]
            if a == b or b == c or a == c:
                continue
            yield (a, c, b) if k & 1 else (a, b, c)

    # -- validation ---------------------------------------------------------

    def check(self):
        """Return a list of invariant violations; empty means fully conformant."""
        bad = []
        n = len(self.data)

        def want(cond, msg):
            if not cond:
                bad.append(msg)

        want(self.reserved == 0, "header+0x1c = %d, expected 0" % self.reserved)
        want(self.meshes_end == self.geometry_base,
             "meshes end at %d but geometry blocks start at %d"
             % (self.meshes_end, self.geometry_base))
        # Sections across every mesh must tile each geometry block's index range.
        spans = {}
        for m in self.meshes:
            want(m.vertex_stride in (STRIDE_STATIC, STRIDE_SKINNED),
                 "%s: vertex stride %d" % (m.name, m.vertex_stride))
            want(not m.flags & MESH_FIXED_UP,
                 "%s: fixed-up flag already set on disk" % m.name)
            want(m.center_w == 1.0,
                 "%s: bounding centre w = %r, expected 1.0" % (m.name, m.center_w))
            if m.bone_count:
                want(m.bone_offset == m.offset + MESH_HEADER_SIZE,
                     "%s: bones not at mesh+0x60" % m.name)
            after_bones = m.offset + MESH_HEADER_SIZE + m.bone_count * BONE_SIZE
            if m.sections:
                want(m.section_offset == after_bones,
                     "%s: sections do not follow the bone array" % m.name)
            for s in m.sections:
                geom = self.geometry(s)
                if geom is None:
                    bad.append("%s: section %d geometry pointer %d is not a block"
                               % (m.name, s.index, s.geometry_offset))
                    continue
                spans.setdefault(geom.offset, []).append(
                    (s.first_index, s.index_count))
                want(s.material_offset + MATERIAL_SIZE <= n,
                     "%s: section %d material runs past EOF" % (m.name, s.index))
                want(s.center_w == 1.0,
                     "%s: section %d centre w = %r, expected 1.0"
                     % (m.name, s.index, s.center_w))
                want(s.palette_size <= m.bone_count,
                     "%s: section %d palette holds %d of %d bones"
                     % (m.name, s.index, s.palette_size, m.bone_count))
                want(all(b < m.bone_count for b in s.palette),
                     "%s: section %d palette names a bone outside the array"
                     % (m.name, s.index))
                if geom.vertex_offset + geom.vertex_count * m.vertex_stride > n:
                    bad.append("%s: vertices run past EOF" % m.name)
        for off, got in spans.items():
            geom = self.geometries[off]
            got.sort()
            cursor = 0
            for first, count in got:
                if first != cursor:
                    bad.append("geometry @%d: section starts at index %d, expected %d"
                               % (off, first, cursor))
                cursor = first + count
            want(cursor == geom.index_count,
                 "geometry @%d: sections cover %d of %d indices"
                 % (off, cursor, geom.index_count))
        for geom in self.geometries.values():
            if geom.index_offset + geom.index_count * 2 > n:
                bad.append("geometry @%d: indices run past EOF" % geom.offset)
                continue
            idx = self.indices(geom)
            if idx and max(idx) >= geom.vertex_count:
                bad.append("geometry @%d: index %d >= vertex count %d"
                           % (geom.offset, max(idx), geom.vertex_count))
        return bad

    def check_bounds(self, limit=4):
        """Check that every bounding sphere actually contains its geometry."""
        bad = []
        for m in self.meshes:
            for s in m.sections:
                geom = self.geometry(s)
                if geom is None:
                    continue
                for a, b, c in self.triangles(s):
                    for i in (a, b, c):
                        p = struct.unpack_from(
                            "<3f", self.data,
                            geom.vertex_offset + i * m.vertex_stride)
                        d = math.sqrt(sum((p[k] - s.center[k]) ** 2 for k in range(3)))
                        if d > s.radius * 1.0001 + 1e-6:
                            bad.append(
                                "%s: section %d vertex %d is %.4f from its centre, "
                                "radius %.4f" % (m.name, s.index, i, d, s.radius))
                            if len(bad) >= limit:
                                return bad
        return bad

    def check_vertices(self, limit=4):
        """Check every vertex, not a sample. Returns (count, problems)."""
        bad = []
        total = 0
        seen = set()
        for m in self.meshes:
            for s in m.sections:
                geom = self.geometry(s)
                if geom is None or geom.offset in seen:
                    continue
                seen.add(geom.offset)
                if geom.vertex_offset + geom.vertex_count * m.vertex_stride > len(self.data):
                    continue
                for i in range(geom.vertex_count):
                    base = geom.vertex_offset + i * m.vertex_stride
                    total += 1
                    pos = struct.unpack_from("<3f", self.data, base + V_POSITION)
                    if not all(math.isfinite(c) for c in pos):
                        bad.append("non-finite position at vertex %d" % i)
                    nx, ny, nz = unpack_normal(_u32(self.data, base + V_NORMAL))
                    length = math.sqrt(nx * nx + ny * ny + nz * nz)
                    if not 0.97 < length < 1.03:
                        bad.append("normal at vertex %d has length %.4f" % (i, length))
                    if struct.unpack_from("<2I", self.data, base + V_RESERVED) != (0, 0):
                        bad.append("reserved slot at vertex %d is non-zero" % i)
                    if m.vertex_stride == STRIDE_SKINNED:
                        bones = _u32(self.data, base + V_BONES)
                        weights = _u32(self.data, base + V_WEIGHTS)
                        if bones >> 24 or weights >> 24:
                            bad.append("vertex %d uses a fourth bone slot" % i)
                        total_w = sum((weights >> (8 * k)) & 0xFF for k in range(3))
                        if not 254 <= total_w <= 256:
                            bad.append("vertex %d blend weights sum to %d"
                                       % (i, total_w))
                    if len(bad) >= limit:
                        return total, bad
        return total, bad

    def check_skin(self, limit=4):
        """Check that every drawn vertex indexes inside its section's palette."""
        bad = []
        for m in self.meshes:
            if m.vertex_stride != STRIDE_SKINNED:
                continue
            for s in m.sections:
                geom = self.geometry(s)
                if geom is None:
                    continue
                for tri in self.triangles(s):
                    for i in tri:
                        for b, _w in self.skin(geom, m.vertex_stride, i):
                            if b >= s.palette_size:
                                bad.append(
                                    "%s: section %d vertex %d names palette entry "
                                    "%d of %d" % (m.name, s.index, i, b,
                                                  s.palette_size))
                                if len(bad) >= limit:
                                    return bad
        return bad

    # -- export -------------------------------------------------------------

    def write_obj(self, out, mtl_name=None):
        """Write every mesh as one OBJ group apiece. Returns (verts, tris)."""
        nv = nt = 0
        if mtl_name:
            out.write("mtllib %s\n" % mtl_name)
        out.write("# exported by tools/xbmesh.py from %s\n"
                  % os.path.basename(self.path))
        base_of = {}
        for m in self.meshes:
            # One shared vertex pool per geometry block; emit each block once.
            for s in m.sections:
                geom = self.geometry(s)
                if geom is None or geom.offset in base_of:
                    continue
                base_of[geom.offset] = nv + 1          # OBJ indices are 1-based
                for i in range(geom.vertex_count):
                    pos, nrm, uv, _ = self.vertex(geom, m.vertex_stride, i)
                    out.write("v %.6f %.6f %.6f\n" % pos)
                    out.write("vn %.6f %.6f %.6f\n" % nrm)
                    out.write("vt %.6f %.6f\n" % (uv[0], 1.0 - uv[1]))
                    nv += 1
        for m in self.meshes:
            out.write("g %s\n" % m.name)
            for s in m.sections:
                geom = self.geometry(s)
                if geom is None:
                    continue
                base = base_of[geom.offset]
                tex = self.material(s).used_textures
                if tex:
                    out.write("usemtl %s\n" % tex[0].name)
                for a, b, c in self.triangles(s):
                    a, b, c = a + base, b + base, c + base
                    out.write("f %d/%d/%d %d/%d/%d %d/%d/%d\n"
                              % (a, a, a, b, b, b, c, c, c))
                    nt += 1
        return nv, nt


# -- corpus iteration -------------------------------------------------------

def _iter_meshes(root):
    """Yield (label, bytes) for every mesh under `root`, loose or inside .ST2."""
    if os.path.isfile(root):
        with open(root, "rb") as f:
            yield root, f.read()
        return
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import st2
    for dirpath, _, names in os.walk(root):
        for n in sorted(names):
            path = os.path.join(dirpath, n)
            if n.lower().endswith(".xbmesh"):
                with open(path, "rb") as f:
                    yield path, f.read()
            elif n.lower().endswith(".st2"):
                with st2.Stash(path) as s:
                    for e in s.entries:
                        if e.name.endswith(".XBMESH"):
                            yield "%s!%s" % (n, e.name), s.read(e)


# -- commands ---------------------------------------------------------------

def cmd_info(paths):
    for path in paths:
        mf = MeshFile.open(path)
        print("=== %s (%d bytes)" % (os.path.basename(path), len(mf.data)))
        print("  version 0x%x%s, %d mesh(es), %d geometry block(s)"
              % (mf.version, "" if mf.loadable else " -- REJECTED by the engine",
                 len(mf.meshes), len(mf.geometries)))
        for m in mf.meshes:
            print("  mesh %-24s flags=%08x %s stride=%d bones=%d sections=%d"
                  % (m.name, m.flags, "skinned" if m.skinned else "static ",
                     m.vertex_stride, m.bone_count, len(m.sections)))
        for g in sorted(mf.geometries.values(), key=lambda g: g.offset):
            print("  geom %-8s %6d verts @%-8d %6d indices @%-8d"
                  % (g.kind, g.vertex_count, g.vertex_offset,
                     g.index_count, g.index_offset))
        problems = mf.check()
        print("  invariants: " + ("OK" if not problems else "; ".join(problems[:3])))


def cmd_list(paths):
    for path in paths:
        mf = MeshFile.open(path)
        print("# %s" % path)
        print("%-5s %-6s %8s %8s %6s  %s"
              % ("sec", "geom", "first", "count", "tris", "textures"))
        for m in mf.meshes:
            for s in m.sections:
                tex = " ".join("%d:%s" % (t.slot, t.name)
                               for t in mf.material(s).used_textures)
                print("%-5d %-6d %8d %8d %6d  %s"
                      % (s.index, s.geometry_offset, s.first_index,
                         s.index_count, sum(1 for _ in mf.triangles(s)), tex))


def cmd_obj(path, outpath):
    mf = MeshFile.open(path)
    with open(outpath, "w") as out:
        nv, nt = mf.write_obj(out)
    print("wrote %s: %d vertices, %d triangles" % (outpath, nv, nt))


def cmd_verify(root):
    files = ok = rejected = 0
    verts = 0
    problems = []
    for label, data in _iter_meshes(root):
        files += 1
        try:
            mf = MeshFile(data, label)
        except ValueError as exc:
            problems.append((label, [str(exc)]))
            continue
        if not mf.loadable:
            rejected += 1
            continue
        bad = mf.check()
        n, vbad = mf.check_vertices()
        verts += n
        bad += vbad + mf.check_bounds() + mf.check_skin()
        if bad:
            problems.append((label, bad))
        else:
            ok += 1
    print("%d/%d XBMESH files fully conformant, %d vertices checked"
          % (ok, files - rejected, verts))
    if rejected:
        print("%d file(s) skipped: version the shipped engine rejects" % rejected)
    for label, bad in problems[:20]:
        print("  %s: %s" % (label, "; ".join(bad[:3])))
    return 0 if ok == files - rejected else 1


def main(argv):
    if len(argv) < 3:
        print(__doc__.strip())
        return 2
    cmd, args = argv[1], argv[2:]
    if cmd == "info":
        cmd_info(args)
    elif cmd == "list":
        cmd_list(args)
    elif cmd == "obj":
        if len(args) != 2:
            print("obj needs <file.xbmesh> <out.obj>")
            return 2
        cmd_obj(args[0], args[1])
    elif cmd == "verify":
        return cmd_verify(args[0])
    else:
        print("unknown command %r" % cmd)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
