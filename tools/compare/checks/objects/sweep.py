"""OBJECTS.md 5: could a drifting static level object be under the board at
the crash records the census leaves to the object test?

The beach script (<beach>.BEACH in the beach's archive) places static
entities at a fixed position and spawn time. Once spawned, each one drifts
every frame by (-rate, 0, -c) * dt (FUN_004b99d0 0x4b99f8..0x4b9a3a, through
FUN_005c1d80: rate = 0x948cc8, the wave region's word 5; c = 0x948cac,
wave2 word 0), unless it was given 'dont_move'. Its collision shape is the
'collide' mesh named in its .ENT; this script uses that mesh's axis-aligned
box in the entity's local frame placed at the scripted position (an
inference: the entities on the recorded beaches carry no rotate/scale, any
that do are reported and skipped, and the parent transform is taken as
identity).

What is unknown from the records: tau, the time since the object spawned
(the spawn reads the session clock 0x71c07c, which is not recorded, and a
ride start resets the list). So for each crash record N+1 this script
solves, per object, for the tau interval in which the board point (the
body position at N+1, grown by MARGIN on every side for the board's
bounding sphere, whose radius is not recorded; MARGIN 0.5 is FITTED, a
guess) lies inside the object's
box, taking rate and c from record N+1 as constant over tau. For two
crashes in one recording it then asks whether one spawn explains both:
the drift between them is integrated record by record from the recorded
rate and c.

Inputs: record N+1's body position, wave word 5, wave2 word 0; the beach
script and collide meshes from the game data. Nothing from a later record.
This is a feasibility test, not a prediction: no hit is predicted, only
ruled in or out.

    python tools/compare/checks/objects/sweep.py [--margin M] [NAME:FRAME ...]

Default targets: the three Sebastian pairs crash0c.py leaves to the object
test. Prints at most 40 lines; detail to .superpowers/lane/objects_sweep.txt.
"""
import os
import re
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.abspath(os.path.join(HERE, "..", "..")))
sys.path.insert(0, os.path.abspath(os.path.join(HERE, "..", "..", "..")))
import dataroot  # noqa: E402
import snapshot  # noqa: E402
import st2  # noqa: E402  (tools/st2.py)

REPO = os.path.abspath(os.path.join(HERE, "..", "..", "..", ".."))
LANE = os.path.join(REPO, ".superpowers", "lane")
DT = 1.0 / 60.0
DEFAULT = ["plan7_slide_seb_0xf:6798", "plan7_slide_seb_0xf:7056", "query_sebastian_long_1:6424"]


def snap_path(name):
    p = os.path.join(dataroot.snap_dir(), name + ".snap")
    if os.path.exists(p):
        return p
    return os.path.join(dataroot.captures(), "compare", name + ".snap")


def archive(beach):
    root = os.path.join(dataroot.game(), "Data", "BEACHES")
    for f in os.listdir(root):
        if f.upper().endswith(".ST2") and beach.upper().startswith(f.upper()[:-4]):
            return os.path.join(root, f)
    raise FileNotFoundError(beach)


def text(stash, name):
    e = stash.find(name)
    return None if e is None else stash.read(e).decode("latin1")


def statics(beach):
    """[(label, position, box_min, box_max, moves)] from the beach script."""
    out = []
    with st2.Stash(archive(beach)) as s:
        script = text(s, beach.upper() + ".BEACH") or ""
        for line in script.splitlines():
            line = line.split("//")[0].split()
            if len(line) < 4 or line[0] != "spawn" or line[1] != "static_entity":
                continue
            name = line[3]
            kw = {line[i]: i for i in range(4, len(line))}
            if "position" not in kw:
                continue
            i = kw["position"]
            pos = tuple(float(v) for v in line[i + 1:i + 4])
            if any(k in kw for k in ("rotate_x", "rotate_y", "rotate_z", "scale")):
                out.append((name, pos, None, None, False))
                continue
            ent = text(s, name.upper() + ".ENT") or ""
            m = re.search(r'collide\s+meshfile\s+"([^"]+)"', ent)
            if not m:
                out.append((name, pos, None, None, "dont_move" not in kw))
                continue
            mesh = text(s, m.group(1).upper() + ".TXTMESH") or ""
            vs = [tuple(map(float, v)) for v in re.findall(r"vert\s+(\S+)\s+(\S+)\s+(\S+)", mesh)]
            if not vs:
                out.append((name, pos, None, None, "dont_move" not in kw))
                continue
            mn = tuple(min(v[k] for v in vs) for k in range(3))
            mx = tuple(max(v[k] for v in vs) for k in range(3))
            out.append((name, pos, mn, mx, "dont_move" not in kw))
    return out


def tau_window(p, pos, mn, mx, vel, margin):
    """tau >= 0 with pos + vel*tau + [mn, mx] containing p (grown by margin)
    on x and z; y is checked without tau (no vertical drift)."""
    if not (pos[1] + mn[1] - margin <= p[1] <= pos[1] + mx[1] + margin):
        return None
    lo, hi = 0.0, 1e9
    for k in (0, 2):
        a = p[k] - pos[k] - mx[k] - margin  # vel*tau >= a
        b = p[k] - pos[k] - mn[k] + margin  # vel*tau <= b
        v = vel[k]
        if abs(v) < 1e-9:
            if not (a <= 0.0 <= b):
                return None
            continue
        t1, t2 = sorted((a / v, b / v))
        lo, hi = max(lo, t1), min(hi, t2)
    return (lo, hi) if lo <= hi else None


def load(name, frames):
    """{frame: (pos, rate, c)} for the wanted frames, plus the drift
    integrated from the first wanted frame to each later one."""
    hdr, recs = snapshot.read(snap_path(name))
    want = sorted(frames)
    got, acc, start = {}, [0.0, 0.0], None
    for r in recs:
        if start is not None and r.regions.get("wave") is not None and r.regions.get("wave2") is not None:
            rate = struct.unpack_from("<f", r.regions["wave"], 20)[0]
            c = struct.unpack_from("<f", r.regions["wave2"], 0)[0]
            acc[0] += -rate * r.dt
            acc[1] += -c * r.dt
        if r.frame in frames and r.regions.get("body") is not None:
            pos = struct.unpack_from("<3f", r.regions["body"], 0x20)
            rate = struct.unpack_from("<f", r.regions["wave"], 20)[0]
            c = struct.unpack_from("<f", r.regions["wave2"], 0)[0]
            got[r.frame] = (pos, rate, c, tuple(acc))
            if start is None:
                start = r.frame
        if r.frame >= want[-1] and len(got) == len(want):
            break
    return hdr.get("beach", ""), got


def main():
    args = sys.argv[1:]
    margin = 0.5
    if args[:1] == ["--margin"]:
        margin = float(args[1])
        args = args[2:]
    targets = {}
    for t in args or DEFAULT:
        n, f = t.split(":")
        targets.setdefault(n, []).append(int(f))
    os.makedirs(LANE, exist_ok=True)
    lines = []
    shown = 0
    for name, frames in targets.items():
        beach, got = load(name, frames)
        objs = statics(beach)
        print("%s (%s): %d static entities in the beach script; margin %.2f" % (name, beach, len(objs), margin))
        wins = {}
        for f in sorted(got):
            pos, rate, c, _ = got[f]
            vel = (-rate, 0.0, -c)
            hits = []
            for i, (label, p0, mn, mx, moves) in enumerate(objs):
                if mn is None:
                    lines.append("%s %d: object %d %s skipped (rotated, scaled or no collide mesh)" % (name, f, i, label))
                    continue
                w = tau_window(pos, p0, mn, mx, vel if moves else (0.0, 0.0, 0.0), margin)
                if w:
                    hits.append((i, label, w))
            wins[f] = hits
            desc = ", ".join("#%d %s tau %.2f..%.2f s" % (i, lab, w[0], w[1]) for i, lab, w in hits) or "none"
            line = "  frame %d pos %.2f %.2f %.2f drift (%.2f, 0, %.2f)/s: %s" % (f, pos[0], pos[1], pos[2], -rate, -c, desc)
            lines.append(line.strip())
            if shown < 30:
                print(line)
                shown += 1
        fs = sorted(got)
        for a, b in zip(fs, fs[1:]):
            da = got[b][3][0] - got[a][3][0], got[b][3][1] - got[a][3][1]
            gap = (b - a) * DT
            ok = []
            for i, lab, wa in wins[a]:
                for j, labj, wb in wins[b]:
                    # same object, one spawn: tau_b = tau_a + gap (drift da)
                    if i == j and wa[0] + gap <= wb[1] and wb[0] <= wa[1] + gap:
                        ok.append("#%d" % i)
            line = "  one spawn for frames %d and %d (%.2f s apart, drift %.1f, %.1f): %s" % (
                a, b, gap, da[0], da[1], ", ".join(ok) if ok else "no object fits both")
            lines.append(line.strip())
            print(line)
    with open(os.path.join(LANE, "objects_sweep.txt"), "w") as fh:
        fh.write("\n".join(lines) + "\n")
    print("detail: .superpowers/lane/objects_sweep.txt")


if __name__ == "__main__":
    main()
