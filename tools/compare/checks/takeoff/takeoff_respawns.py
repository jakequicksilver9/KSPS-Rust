"""Print the frame of every respawn record (state 0x54 -> 4) in a take-off
recording, one per line (TAKEOFF.md section 8)."""
import os, struct, sys
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", ".."))
import snapshot

for path in sys.argv[1:]:
    _, recs = snapshot.read(path)
    prev = None
    for r in recs:
        st = struct.unpack_from("<I", r.regions["player"], 0x2C)[0]
        if prev == 0x54 and st == 4:
            print(r.frame)
        prev = st
