"""Read-only: the player pointer P, then the given P-relative dwords/floats and absolute
dwords. python3 peek.py [p:0xOFF[:f]] [a:0xADDR[:f]] ... (no stepping, no writes)."""
import struct
import sys

import common  # noqa: F401 (puts tools/compare on the path)
import tap_real

pid = tap_real.find_pid()
p = tap_real.Proc(pid[0] if isinstance(pid, list) else pid)
P = tap_real.player_ptr(p, 0)
print("P %#x" % P)
for arg in sys.argv[1:]:
    kind, off = arg.split(":")[:2]
    fl = arg.endswith(":f")
    addr = (P if kind == "p" else 0) + int(off, 0)
    raw = p.read(addr, 4)
    v = struct.unpack("<f" if fl else "<I", raw)[0]
    print("%s %#x = %s" % (arg, addr, ("%.6f" % v) if fl else "%#x" % v))
