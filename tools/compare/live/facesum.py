"""Summarise face.py logs (offline, no game): per start kind and input, for each
trial the lip test at the start, the 0x181c requests made and the states other
than riding (0x4a/0x1c/0x3d/0x32) that followed, with the record each starts.

python3 facesum.py ../../../captures/compare/plan7_face_seb_lip.log ...
"""
import collections
import re
import sys

RIDING = {"0x4a", "0x1c", "0x3d", "0x32"}
out = collections.OrderedDict()
for fn in sys.argv[1:]:
    beach = None
    cur = None
    for line in open(fn):
        m = re.match(r"beach (\S+)", line)
        if m:
            beach = m.group(1)
        m = re.match(r"trial (\S+) (\S+) s(\d+) gap (\d+): rec (\d+) .* zone (\S+) st .* lip-test (\d)", line)
        if m:
            kind, name, si, gap, rec, zone, lip = m.groups()
            cur = {"req": [], "start": int(rec), "zone": zone, "lip": lip, "si": si, "downs": []}
            continue
        if cur is None:
            continue
        m = re.match(r"\s+rec (\d+) st \S+ zone \S+: .*181c (\S+)->(-?0x[0-9a-f]+)", line)
        if m:
            cur["req"].append("%s@+%d" % (m.group(3), int(m.group(1)) - cur["start"]))
        m = re.match(r"\s+down rec (\d+)", line)
        if m:
            cur["downs"].append(int(m.group(1)) - cur["start"])
        m = re.match(r"  RESULT (\S+) (\S+) s(\d+): (.*)", line)
        if m:
            seq = [x.split("@") for x in m.group(4).split()]
            other = ["%s@+%d" % (t.split("/")[0], int(r.split("x")[0]) - cur["start"])
                     for t, r in (x for x in seq if len(x) == 2) if t.split("/")[0] not in RIDING]
            key = (beach, m.group(1), m.group(2))
            out.setdefault(key, []).append("s%s z%s lip%s downs %s req %s states %s" % (
                cur["si"], cur["zone"], cur["lip"], ",".join("+%d" % d for d in cur["downs"]),
                " ".join(cur["req"]) or "-", " ".join(other) or "-"))
            cur = None
for (beach, kind, name), trials in out.items():
    print("%s %s %s" % (beach, kind, name))
    for t in trials:
        print("    " + t)
