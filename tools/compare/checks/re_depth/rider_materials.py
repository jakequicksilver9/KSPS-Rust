"""For every XBMESH in the game's stashes, read each section's material flag
word (bit 0 = goes to the scene's sorted translucent list in FUN_005fd490) and
slot-0 blend mode (material +0x38, FUN_005f8860). Prints a histogram of
(flag bit 0, blend mode) for meshes whose name matches the patterns given on
the command line (case-insensitive substrings of DIR/STASH/MESH), plus totals.
Detail (mesh, section, flags, mode) goes to .superpowers/lane/rider_materials.txt.
usage: py rider_materials.py [--root SUBDIR_OF_DATA] [--flat] PATTERN [PATTERN ...]
"""
import os, struct, sys, collections
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "..", ".."))       # tools/
sys.path.insert(0, os.path.join(HERE, "..", ".."))             # tools/compare
import st2, dataroot  # noqa: E402

args = sys.argv[1:]
sub = "Data"
if "--root" in args:
    i = args.index("--root"); sub = os.path.join("Data", args[i + 1]); del args[i:i + 2]
depth1 = "--flat" in args
args = [a for a in args if a != "--flat"]
pats = [p.upper() for p in args] or ["BOARD"]
u32 = lambda b, o: struct.unpack_from("<I", b, o)[0]
hist, rows, seen = collections.Counter(), [], set()
for dirpath, dirs, files in os.walk(os.path.join(dataroot.game(), sub)):
    if depth1:
        dirs[:] = []
    for f in files:
        if not f.upper().endswith(".ST2"):
            continue
        with st2.Stash(os.path.join(dirpath, f)) as s:
            for e in s.entries:
                try:
                    name = e.name
                except Exception:
                    continue
                up = name.upper()
                where = (os.path.relpath(dirpath, dataroot.game()) + "/" + f + "/" + up).upper().replace("\\", "/")
                if not up.endswith(".XBMESH") or not any(p in where for p in pats):
                    continue
                data = s.read(e)
                if data[:4] != b"XBXM":
                    continue
                off = 0x20
                for _ in range(u32(data, 8)):
                    mname = data[off + 0x10:off + 0x30].split(b"\0")[0].decode("latin1")
                    nsec, soff = u32(data, off + 0x54), u32(data, off + 0x58)
                    for i in range(nsec):
                        mo = u32(data, soff + i * 0x54 + 0x0c)
                        flags = u32(data, mo)
                        mode = u32(data, mo + 0x38)
                        key = (up, mname, i)
                        if key in seen:
                            continue
                        seen.add(key)
                        hist[(flags & 1, mode)] += 1
                        rows.append(f"{f} {name} {mname} s{i} flags={flags:#x} bit0={flags & 1} mode={mode}")
                    off += u32(data, off + 0x0c)
out = os.path.join(HERE, "..", "..", "..", "..", ".superpowers", "lane", "rider_materials.txt")
open(out, "w").write("\n".join(rows) + "\n")
print(f"patterns {pats}: {len(rows)} sections")
for (b0, mode), n in sorted(hist.items()):
    print(f"  translucent-list bit0={b0} blend mode={mode}: {n}")
