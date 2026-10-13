"""ANMX (NGL skeletal animation) reader and validator.

Format recovered from `kspsOLD.exe` (SHA-256 0e454e45...f5c6d) by static
analysis only -- see docs/anmx-format.md for the evidence trail.

Like XBMESH, an ANMX file is a memory image: the loader at 0x409fb0 reads it
whole and rewrites embedded offsets into pointers in place, so every "offset"
here is a byte offset from the start of the file. A file carries both the
skeleton (a first-child / next-sibling tree of named nodes) and the animation
(per-node keyframe streams for position, rotation and scale).

Node names use exactly the 6-bit packed encoding of the ST2 index key, so
`st2.unpack_name` decodes them.

Usage:
    python anmx.py info     <file.anmx> [...]     # header + channel summary
    python anmx.py skeleton <file.anmx>           # the node tree
    python anmx.py keys     <file.anmx> <node>    # every key of one node
    python anmx.py pose     <file.anmx> <time>    # local transforms at `time`
    python anmx.py verify   <data-root>           # corpus-wide check, .ST2 aware
"""

import math
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import st2

MAGIC = b"ANMX"
MAGIC_LOADED = b"ZNMX"   # the loader stamps a 'Z' over byte 0 once fixed up
VERSION = 0x100
HEADER_SIZE = 0x20
NODE_SIZE = 0x40
TRACK_SIZE = 0x14
STREAM_HEADER = 8

# Channel order is the order of the three stream offsets in the track record,
# and matches the engine's own debug dump (quaternion / position / scale).
POSITION, ROTATION, SCALE = 0, 1, 2
CHANNEL_NAMES = ("position", "rotation", "scale")
CHANNEL_COMPONENTS = (3, 4, 1)              # floats per key, after the time
KEY_SIZE = tuple(4 + 4 * n for n in CHANNEL_COMPONENTS)   # 16, 20, 8


def _u32(buf, off):
    return struct.unpack_from("<I", buf, off)[0]


def _f32(buf, off):
    return struct.unpack_from("<f", buf, off)[0]


class Stream:
    """One channel's keyframes: a count, a runtime cursor, then the keys."""

    __slots__ = ("channel", "offset", "count", "_buf")

    def __init__(self, buf, off, channel):
        self._buf = buf
        self.channel = channel
        self.offset = off
        self.count = _u32(buf, off)

    @property
    def key_size(self):
        return KEY_SIZE[self.channel]

    @property
    def size(self):
        """Total bytes this stream occupies, header included."""
        return STREAM_HEADER + self.count * self.key_size

    def key(self, i):
        """Return (time, value) where value is a tuple of 1, 3 or 4 floats."""
        off = self.offset + STREAM_HEADER + i * self.key_size
        n = CHANNEL_COMPONENTS[self.channel]
        time = _f32(self._buf, off)
        return time, struct.unpack_from("<%df" % n, self._buf, off + 4)

    def keys(self):
        return [self.key(i) for i in range(self.count)]

    def sample(self, time):
        """Linear sample. Rotation uses nlerp on the shortest arc."""
        if self.count == 0:
            return None
        t0, v0 = self.key(0)
        if time <= t0 or self.count == 1:
            return v0
        for i in range(1, self.count):
            t1, v1 = self.key(i)
            if time <= t1:
                span = t1 - t0
                u = 0.0 if span <= 0.0 else (time - t0) / span
                if self.channel == ROTATION:
                    if sum(a * b for a, b in zip(v0, v1)) < 0.0:
                        v1 = tuple(-c for c in v1)
                    out = tuple(a + (b - a) * u for a, b in zip(v0, v1))
                    length = math.sqrt(sum(c * c for c in out)) or 1.0
                    return tuple(c / length for c in out)
                return tuple(a + (b - a) * u for a, b in zip(v0, v1))
            t0, v0 = t1, v1
        return v0

    def __repr__(self):
        return "<Stream %s %d keys>" % (CHANNEL_NAMES[self.channel], self.count)


class Track:
    """A 20-byte record holding a node's duration, a flag and three streams."""

    __slots__ = ("offset", "duration", "is_root", "streams")

    def __init__(self, buf, off):
        self.offset = off
        self.duration = _f32(buf, off)
        # 1 on node 0's track in every one of the 2,359 shipped files, 0 on all
        # others, so it marks the root rather than carrying per-track state.
        self.is_root = _u32(buf, off + 4)
        self.streams = []
        for channel in range(3):
            so = _u32(buf, off + 8 + channel * 4)
            self.streams.append(Stream(buf, so, channel) if so else None)

    def stream(self, channel):
        return self.streams[channel]

    def __repr__(self):
        have = [CHANNEL_NAMES[c] for c, s in enumerate(self.streams) if s]
        return "<Track %.4fs %s>" % (self.duration, "+".join(have) or "empty")


class Node:
    """A 64-byte skeleton node: packed name, tree links, and its track."""

    __slots__ = ("index", "offset", "name", "first_child", "next_sibling",
                 "track_offset", "second_offset", "track")

    def __init__(self, buf, off, index):
        self.index = index
        self.offset = off
        self.name = st2.unpack_name(struct.unpack_from("<4Q", buf, off))
        # Both links are node *indices*, not byte offsets; 0 means "none",
        # which is unambiguous because node 0 is always the root.
        self.first_child = _u32(buf, off + 0x20)
        self.next_sibling = _u32(buf, off + 0x24)
        self.track_offset = _u32(buf, off + 0x28)
        self.second_offset = _u32(buf, off + 0x2C)
        self.track = Track(buf, self.track_offset) if self.track_offset else None

    def __repr__(self):
        return "<Node %d %r %s>" % (self.index, self.name, self.track)


class Animation:
    """A parsed .ANMX file."""

    def __init__(self, data, path="<memory>"):
        self.path = path
        self.data = data
        if data[:4] != MAGIC:
            raise ValueError("not an ANMX file (magic %r)" % data[:4])
        (self.version, self.field08, self.field0c, self.duration,
         node_count, self.rig_id, self.anim_id) = struct.unpack_from("<IIffIII", data, 4)
        self.nodes = [Node(data, HEADER_SIZE + i * NODE_SIZE, i)
                      for i in range(node_count)]
        self.nodes_end = HEADER_SIZE + node_count * NODE_SIZE

    @classmethod
    def open(cls, path):
        with open(path, "rb") as f:
            return cls(f.read(), path)

    @property
    def loadable(self):
        return self.version == VERSION

    def find(self, name):
        name = name.upper()
        for n in self.nodes:
            if n.name == name:
                return n
        return None

    def children(self, node):
        """Walk the first-child / next-sibling chain into a list."""
        out = []
        i = node.first_child
        while i:
            out.append(self.nodes[i])
            i = self.nodes[i].next_sibling
        return out

    def walk(self, node=None, depth=0):
        """Depth-first (node, depth) over the tree, starting at the root."""
        node = node or self.nodes[0]
        yield node, depth
        for child in self.children(node):
            for item in self.walk(child, depth + 1):
                yield item

    def pose(self, time):
        """Sample every node, returning {index: (position, rotation, scale)}.

        Values are local to the parent. A node whose channel is absent is not
        animated on that channel at all: the rest value comes from the bone
        matrices in the companion .XBMESH, which this file does not carry.
        """
        out = {}
        for n in self.nodes:
            if n.track is None:
                out[n.index] = (None, None, None)
                continue
            out[n.index] = tuple(
                s.sample(time) if s else None for s in n.track.streams)
        return out

    # -- validation ---------------------------------------------------------

    def check(self):
        """Return a list of invariant violations; empty means fully conformant."""
        bad = []
        n = len(self.data)

        def want(cond, msg):
            if not cond:
                bad.append(msg)

        want(self.version == VERSION,
             "version 0x%x != 0x%x" % (self.version, VERSION))
        want(self.field08 == 1, "header+0x08 = %d, expected 1" % self.field08)
        want(bool(self.nodes), "no nodes")
        spans = []
        for node in self.nodes:
            want("?" not in node.name,
                 "node %d name does not decode" % node.index)
            want(node.first_child < len(self.nodes),
                 "node %d first_child %d out of range" % (node.index, node.first_child))
            want(node.next_sibling < len(self.nodes),
                 "node %d next_sibling %d out of range" % (node.index, node.next_sibling))
            want(node.second_offset == 0,
                 "node %d uses the second track record" % node.index)
            if node.track is None:
                continue
            want(node.track_offset + TRACK_SIZE <= n,
                 "node %d track runs past EOF" % node.index)
            want(bool(node.track.is_root) == (node.index == 0),
                 "node %d root flag is %d" % (node.index, node.track.is_root))
            spans.append((node.track_offset, TRACK_SIZE))
            for s in node.track.streams:
                if s is None:
                    continue
                if s.offset + s.size > n:
                    bad.append("node %d %s stream runs past EOF"
                               % (node.index, CHANNEL_NAMES[s.channel]))
                    continue
                spans.append((s.offset, s.size))
                previous = -1.0
                for i in range(s.count):
                    time, value = s.key(i)
                    if not math.isfinite(time) or time < previous - 1e-6:
                        bad.append("node %d %s key %d time %r out of order"
                                   % (node.index, CHANNEL_NAMES[s.channel], i, time))
                        break
                    previous = time
                    if s.channel == ROTATION:
                        length = math.sqrt(sum(c * c for c in value))
                        if not 0.99 < length < 1.01:
                            bad.append("node %d rotation key %d has length %.6f"
                                       % (node.index, i, length))
                    elif not all(math.isfinite(c) and abs(c) < 1e5 for c in value):
                        bad.append("node %d %s key %d is not finite"
                                   % (node.index, CHANNEL_NAMES[s.channel], i))
                if s.count:
                    if s.key(0)[0] != 0.0:
                        bad.append("node %d %s does not start at time 0"
                                   % (node.index, CHANNEL_NAMES[s.channel]))
                    last = s.key(s.count - 1)[0]
                    if abs(last - node.track.duration) > 1e-4 * max(node.track.duration, 1.0):
                        bad.append("node %d %s ends at %.6f, duration %.6f"
                                   % (node.index, CHANNEL_NAMES[s.channel],
                                      last, node.track.duration))
        # The node array, tracks and streams must tile the file without overlap.
        spans.sort()
        cursor = self.nodes_end
        for off, size in spans:
            if off < cursor:
                bad.append("record at %d overlaps the previous one" % off)
                break
            cursor = off + size
        else:
            want(len(self.data) - cursor <= 8,
                 "%d bytes after the last stream" % (len(self.data) - cursor))
        # The tree must reach every node exactly once, with no cycles.
        seen = set()
        stack = [0]
        while stack:
            i = stack.pop()
            if i in seen:
                bad.append("node %d is reachable twice" % i)
                break
            seen.add(i)
            node = self.nodes[i]
            if node.first_child:
                stack.append(node.first_child)
            if node.next_sibling and i != 0:
                stack.append(node.next_sibling)
        else:
            want(len(seen) == len(self.nodes),
                 "tree reaches %d of %d nodes" % (len(seen), len(self.nodes)))
        return bad


def _iter_anims(root):
    """Yield (label, bytes) for every animation under `root`."""
    if os.path.isfile(root):
        with open(root, "rb") as f:
            yield root, f.read()
        return
    for dirpath, _, names in os.walk(root):
        for name in sorted(names):
            path = os.path.join(dirpath, name)
            if name.lower().endswith(".anmx"):
                with open(path, "rb") as f:
                    yield path, f.read()
            elif name.lower().endswith(".st2"):
                with st2.Stash(path) as s:
                    for e in s.entries:
                        if e.name.endswith(".ANMX"):
                            yield "%s!%s" % (name, e.name), s.read(e)


# -- commands ---------------------------------------------------------------

def cmd_info(paths):
    for path in paths:
        a = Animation.open(path)
        counts = [0, 0, 0]
        keys = [0, 0, 0]
        for node in a.nodes:
            if node.track is None:
                continue
            for c, s in enumerate(node.track.streams):
                if s:
                    counts[c] += 1
                    keys[c] += s.count
        print("=== %s (%d bytes)" % (os.path.basename(path), len(a.data)))
        print("  version 0x%x, %d nodes, %.4f s" % (a.version, len(a.nodes), a.duration))
        print("  rig id 0x%08x, animation id 0x%08x" % (a.rig_id, a.anim_id))
        print("  header+0x0c = %g" % a.field0c)
        for c in range(3):
            print("  %-9s %4d node(s), %6d keys" % (CHANNEL_NAMES[c], counts[c], keys[c]))
        problems = a.check()
        print("  invariants: " + ("OK" if not problems else "; ".join(problems[:3])))


def cmd_skeleton(path):
    a = Animation.open(path)
    for node, depth in a.walk():
        have = ""
        if node.track:
            have = " ".join("%s:%d" % (CHANNEL_NAMES[c], s.count)
                            for c, s in enumerate(node.track.streams) if s)
        print("%s%-3d %-20s %s" % ("  " * depth, node.index,
                                   node.name or "<root>", have))


def cmd_keys(path, which):
    a = Animation.open(path)
    node = a.nodes[int(which)] if which.isdigit() else a.find(which)
    if node is None:
        print("no node named %r" % which)
        return 1
    print("# %s node %d %r" % (os.path.basename(path), node.index, node.name))
    if node.track is None:
        print("  no track")
        return 0
    for c, s in enumerate(node.track.streams):
        if s is None:
            continue
        print("  %s (%d keys)" % (CHANNEL_NAMES[c], s.count))
        for i in range(s.count):
            time, value = s.key(i)
            print("    %8.4f  %s" % (time, " ".join("%9.5f" % v for v in value)))
    return 0


def cmd_pose(path, time):
    a = Animation.open(path)
    time = float(time)
    sampled = a.pose(time)
    print("# %s at %.4f s of %.4f" % (os.path.basename(path), time, a.duration))
    for node, depth in a.walk():
        pos, rot, scale = sampled[node.index]
        bits = []
        if pos:
            bits.append("t=(%.4f %.4f %.4f)" % pos)
        if rot:
            bits.append("q=(%.4f %.4f %.4f %.4f)" % rot)
        if scale:
            bits.append("s=%.4f" % scale[0])
        print("%s%-20s %s" % ("  " * depth, node.name or "<root>",
                              "  ".join(bits) or "-"))


def cmd_verify(root):
    files = ok = 0
    nodes = keys = 0
    problems = []
    for label, data in _iter_anims(root):
        files += 1
        try:
            a = Animation(data, label)
        except ValueError as exc:
            problems.append((label, [str(exc)]))
            continue
        nodes += len(a.nodes)
        for node in a.nodes:
            if node.track:
                keys += sum(s.count for s in node.track.streams if s)
        bad = a.check()
        if bad:
            problems.append((label, bad))
        else:
            ok += 1
    print("%d/%d ANMX files fully conformant, %d nodes and %d keys checked"
          % (ok, files, nodes, keys))
    for label, bad in problems[:20]:
        print("  %s: %s" % (label, "; ".join(bad[:3])))
    return 0 if ok == files else 1


def main(argv):
    if len(argv) < 3:
        print(__doc__.strip())
        return 2
    cmd, args = argv[1], argv[2:]
    if cmd == "info":
        cmd_info(args)
    elif cmd == "skeleton":
        cmd_skeleton(args[0])
    elif cmd == "keys":
        if len(args) != 2:
            print("keys needs <file.anmx> <node name or index>")
            return 2
        return cmd_keys(args[0], args[1])
    elif cmd == "pose":
        if len(args) != 2:
            print("pose needs <file.anmx> <time in seconds>")
            return 2
        cmd_pose(args[0], args[1])
    elif cmd == "verify":
        return cmd_verify(args[0])
    else:
        print("unknown command %r" % cmd)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
