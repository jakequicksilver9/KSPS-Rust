"""Code hooks for TRICK.md 12.7 LIVE_REQUEST 1 (the three-key rows' third consume).

Two stubs in the zero padding after .text, output in the zero padding after .data1
(below snap_real's query-tap copy at 0xcddf00). Written only while the game is held at
the frame-begin breakpoint (no thread is in the matcher or the world update then).

1. Site 0x4f1aa1 (`push 1; push ebx; mov ecx,esi`, 5 bytes; the top of the third
   consume's loop, after `mov ebp,[esp+0x1c]` and `mov bl,[esp+ebp*4+0x48]`):
   jmp to stub 1, which stores (G_FRAME, EBP, EBX, ESP) into an 8-entry ring and
   counts the hits, then runs the five bytes and jumps to 0x4f1aa6. ESP is the value
   at the site (the read's ESP).
2. Site 0x52832b (`mov edx,[ecx]; push eax; call [edx+4]`, 6 bytes; the world
   update's call of the player update): jmp to stub 2, which runs `mov edx,[ecx];
   push eax`, copies the 0x320 bytes at ESP (the ESP the call is made with) and
   G_FRAME into the output, then `push 0x528331; jmp [edx+4]`, so the callee sees
   the same stack and return address as the original call.

Output block (region `hook`, HOOK_SIZE bytes from OUT):
  +0x00 u32 hits so far (stub 1); +0x04 8 x (frame, ebp, ebx, esp) u32, entry
  hits % 8; +0x84 u32 G_FRAME of the dump; +0x88 the 0x320-byte dump.
Removing puts the site bytes back; the stubs stay (unreached, inert).
"""
import struct

SITE1, SITE1_ORIG, BACK1 = 0x4F1AA1, "6a01538bce", 0x4F1AA6
SITE2, SITE2_ORIG, RET2 = 0x52832B, "8b1150ff5204", 0x528331
CAVE1, CAVE2 = 0x62DD00, 0x62DD80     # .text ends 0x62d322; the query stub ends 0x62dcc0
OUT = 0xCDDB00                        # .data1 ends 0xcdd8e0; the query copy is at 0xcddf00
CNT, RING, NRING = OUT, OUT + 4, 8
DFRAME, DUMP, DUMP_SIZE = OUT + 0x84, OUT + 0x88, 0x320
HOOK_SIZE = 0x88 + DUMP_SIZE          # 0x3a8, ends 0xcddea8
G_FRAME = 0xB7CF88

d32 = lambda v: struct.pack("<I", v & 0xFFFFFFFF)


def rel(src_end, dst):
    return struct.pack("<i", dst - src_end)


def stub1():
    b = bytearray()
    b += b"\x50\x51"                                  # push eax; push ecx
    b += b"\xa1" + d32(CNT)                           # mov eax,[CNT]
    b += b"\x83\xe0\x07"                              # and eax,7
    b += b"\xc1\xe0\x04"                              # shl eax,4
    b += b"\x8b\x0d" + d32(G_FRAME)                   # mov ecx,[G_FRAME]
    b += b"\x89\x88" + d32(RING)                      # mov [eax+RING],ecx
    b += b"\x89\xa8" + d32(RING + 4)                  # mov [eax+RING+4],ebp
    b += b"\x89\x98" + d32(RING + 8)                  # mov [eax+RING+8],ebx
    b += b"\x8d\x4c\x24\x08"                          # lea ecx,[esp+8]
    b += b"\x89\x88" + d32(RING + 12)                 # mov [eax+RING+12],ecx
    b += b"\xff\x05" + d32(CNT)                       # inc dword [CNT]
    b += b"\x59\x58"                                  # pop ecx; pop eax
    b += bytes.fromhex(SITE1_ORIG)                    # push 1; push ebx; mov ecx,esi
    b += b"\xe9" + rel(CAVE1 + len(b) + 5, BACK1)     # jmp 0x4f1aa6
    return bytes(b)


def stub2():
    b = bytearray()
    b += b"\x8b\x11\x50"                              # mov edx,[ecx]; push eax
    b += b"\x9c\x60"                                  # pushfd; pushad
    b += b"\x8d\x74\x24\x24"                          # lea esi,[esp+0x24]
    b += b"\xbf" + d32(DUMP)                          # mov edi,DUMP
    b += b"\xb9" + d32(DUMP_SIZE // 4)                # mov ecx,0xc8
    b += b"\xfc\xf3\xa5"                              # cld; rep movsd
    b += b"\xa1" + d32(G_FRAME)                       # mov eax,[G_FRAME]
    b += b"\xa3" + d32(DFRAME)                        # mov [DFRAME],eax
    b += b"\x61\x9d"                                  # popad; popfd
    b += b"\x68" + d32(RET2)                          # push 0x528331
    b += b"\xff\x62\x04"                              # jmp [edx+4]
    return bytes(b)


def site1():
    return b"\xe9" + rel(SITE1 + 5, CAVE1)


def site2():
    return b"\xe9" + rel(SITE2 + 5, CAVE2) + b"\x90"


SITES = ((SITE1, SITE1_ORIG, site1), (SITE2, SITE2_ORIG, site2))


class TrickHook:
    """On while entered; off() puts both sites back. A gamectl detach hook, like
    snap_real.QueryTap, so a signal or atexit restores it while held."""

    def __init__(self, g):
        self.g = g
        self.on = False

    def __enter__(self):
        g = self.g
        if not g.held:
            raise RuntimeError("the trick hook is only written while the game is held")
        for a, orig, new in SITES:
            have = g.read(a, len(bytes.fromhex(orig)))
            if have.hex() not in (orig, new().hex()):
                raise RuntimeError("code at %#x is %s, expected %s" % (a, have.hex(), orig))
        for cave, code in ((CAVE1, stub1()), (CAVE2, stub2())):
            have = g.read(cave, len(code))
            if have not in (bytes(len(code)), code):
                raise RuntimeError("the padding at %#x is not empty" % cave)
        g.on_detach.append(self.off)
        self.on = True
        unhook(g)                       # a leftover from a killed run
        g.write(OUT, bytes(HOOK_SIZE))
        g.write(CAVE1, stub1())
        g.write(CAVE2, stub2())
        g.write(SITE1, site1())
        g.write(SITE2, site2())
        return self

    def __exit__(self, *exc):
        self.off()

    def off(self):
        if not self.on:
            return
        self.on = False
        if self.off in self.g.on_detach:
            self.g.on_detach.remove(self.off)
        if not self.g.held:
            print("trickhook: game not held; hooks left in (gamectl.py --recover removes them)")
            return
        unhook(self.g)


def unhook(g):
    """Put both sites back if hooked; returns how many were."""
    n = 0
    for a, orig, new in SITES:
        if g.read(a, len(new())) == new():
            g.write(a, bytes.fromhex(orig))
            n += 1
    return n


def read(g):
    return g.read(OUT, HOOK_SIZE)


def parse(b):
    """(hits, [(frame, ebp, ebx, esp)] newest last, dump frame, dump bytes)."""
    hits = struct.unpack_from("<I", b, 0)[0]
    ring = []
    for k in range(max(0, hits - NRING), hits):
        ring.append(struct.unpack_from("<4I", b, 4 + 16 * (k % NRING)))
    return hits, ring, struct.unpack_from("<I", b, 0x84)[0], b[0x88:0x88 + DUMP_SIZE]
