"""Read-only: the action map FUN_004c8c80 reads (obj *(0x8cc84c), std::map at
obj+0x18 keyed by action id, FUN_005a7860; the value at node+0x10 holds a list
at node+0x1c with count node+0x20; each list node's +0x8..+0x18 words are the
binding (FUN_00597490's arguments are +0xc and +0x10)). Prints, for the
actions asked (default all), the list entries' words.

python3 bindings.py [0xbf 0xbc ...]
"""
import sys

import tap_real

p = tap_real.Proc(tap_real.find_pid()[0] if isinstance(tap_real.find_pid(), list) else tap_real.find_pid())
obj = p.u32(0x8CC84C)
nil = p.u32(0x90CC6C)
hdr = p.u32(obj + 0x18 + 4)
root = p.u32(hdr + 4)
want = {int(x, 0) for x in sys.argv[1:]}
out = []


def walk(n, depth=0):
    if n == nil or n == hdr or depth > 64:
        return
    walk(p.u32(n), depth + 1)
    key = p.u32(n + 0xC)
    if not want or key in want:
        cnt = p.u32(n + 0x20)
        head = p.u32(n + 0x1C)
        ents = []
        e = p.u32(head)
        k = 0
        while e != head and k < 16:
            ents.append(tuple("%#x" % p.u32(e + o) for o in (0x8, 0xC, 0x10, 0x14)))
            e = p.u32(e)
            k += 1
        out.append((key, cnt, ents))
    walk(p.u32(n + 8), depth + 1)


print("obj %#x map hdr %#x root %#x nil %#x" % (obj, hdr, root, nil))
walk(root)
for key, cnt, ents in out:
    print("action %#x count %d: %s" % (key, cnt, ents))
