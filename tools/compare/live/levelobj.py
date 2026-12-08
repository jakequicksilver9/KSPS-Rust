"""Read-only: the level-object list FUN_004ab790 walks, mgr = *(0x6e8d60), list
head mgr+0x29c, linked through entry+4 (AIRFIX.md 2). One line per entry:
+0xc (break), bytes +0x15 (trigger) +0x16 (break current) +0x18 (enabled), the
object +0x1c, its vtable and the vtable+0xa8 function with its first 16 code
bytes (the answer is read from the code offline). Also mgr+0x2a0 (current break)
and mgr+0x2a8. No stepping, no writes.

python3 levelobj.py
"""
import struct

import common  # noqa: F401 (puts tools/compare on the path)
import tap_real

pid = tap_real.find_pid()
p = tap_real.Proc(pid[0] if isinstance(pid, list) else pid)
mgr = p.u32(0x6E8D60)
print("beach", tap_real.beach_name(p), "mgr %#x" % mgr)
print("mgr+0x2a0 (current break) %d  mgr+0x2a8 %#x" % (struct.unpack("<i", p.read(mgr + 0x2A0, 4))[0],
                                                         p.u32(mgr + 0x2A8)))
e = p.u32(mgr + 0x29C)
fns = {}
n = 0
while e and n < 500:
    obj = p.u32(e + 0x1C)
    vt = p.u32(obj) if obj else 0
    fa8 = p.u32(vt + 0xA8) if vt else 0
    code = p.read(fa8, 16).hex() if fa8 else ""
    fns[fa8] = code
    # 0x41b020 is `mov eax,[ecx+0x70]; shr eax,9; and al,1; ret`: the answer is bit 9
    w70 = p.u32(obj + 0x70) if obj else 0
    print("entry %#x: +0xc %d +0x15 %d +0x16 %d +0x18 %d obj %#x vtable %#x vt+0xa8 %#x "
          "obj+0x70 %#x answer(bit 9) %d" % (
              e, struct.unpack("<i", p.read(e + 0xC, 4))[0], p.u8(e + 0x15), p.u8(e + 0x16),
              p.u8(e + 0x18), obj, vt, fa8, w70, (w70 >> 9) & 1))
    e = p.u32(e + 4)
    n += 1
print("entries", n)
for fa, code in sorted(fns.items()):
    print("code %#x: %s" % (fa, code))
