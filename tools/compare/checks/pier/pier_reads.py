"""Static facts behind LEVEL_BRANCHES.md section 6 (row 9 pier score events).

Reads kspsOLD.exe by virtual address (no recording, no live session) and
checks each byte pattern or constant the account cites. Prints one line per
fact and a summary (at most 40 lines); exit 1 if any fact fails.

Usage: py pier_reads.py
"""
import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'level_branches'))
from pe import PE  # noqa: E402

p = PE()


def raw(va, n):
    o = p.off(va)
    return None if o is None else p.b[o:o + n]


def cstr(va):
    b = raw(va, 64)
    return b.split(b'\0', 1)[0].decode('latin-1') if b else None


def imm32(va, at):
    """The 32-bit immediate at byte `at` of the instruction at `va`."""
    b = raw(va + at, 4)
    return struct.unpack('<I', b)[0]


FLT_MAX, FLT_MIN = 0x7f7fffff, 0x00800000
facts = []


def fact(name, ok, got=''):
    facts.append((name, bool(ok), got))


# Level gate and event ids.
fact('0x4abc48 CMP EAX,9', raw(0x4abc48, 3) == bytes.fromhex('83f809'))
fact('0x4abcc0 PUSH 0xab (event, list A)', raw(0x4abcc0, 5) == bytes.fromhex('68ab000000'))
fact('0x4ac13f PUSH 0xaa (event, list B)', raw(0x4ac13f, 5) == bytes.fromhex('68aa000000'))
pts = [p.u32(0x633300 + 4 * i) for i in (0xaa, 0xab)]
fact('event table 0x633300: 0xaa, 0xab worth 1000', pts == [1000, 1000], pts)
# The two name tests and the find's "not found".
s1, s2 = cstr(0x670744), cstr(0x670734)
fact('0x670744 and 0x670734: the prefix, and the prefix + "_"', s2 == s1 + '_' and len(s1) == 14, (len(s1), len(s2)))
fact('0x682608 (find: not found) = -1', p.u32(0x682608) == 0xffffffff)
# The spawn parser stores the lower-case entity name at obj+0x7c.
fact('0x4b827c LEA ESI,[EBP+0x7c]', raw(0x4b827c, 3) == bytes.fromhex('8d757c'))
fact('0x4b8291 CALL lower-case (0x59f100)', raw(0x4b8291, 5)[0] == 0xe8 and
     (0x4b8291 + 5 + struct.unpack('<i', raw(0x4b8292, 4))[0]) == 0x59f100)
# The board update's query: radius 1.0 pushed, then FUN_004cc580.
fact('0x4b2daf PUSH 1.0 (query radius)', imm32(0x4b2daf, 1) == 0x3f800000)
fact('0x4b2d95 byte M+0xa08 (wiped) and 0x4b2d9f byte M+0xe8 (airborne)',
     raw(0x4b2d95, 6) == bytes.fromhex('8a86080a0000') and raw(0x4b2d9f, 6) == bytes.fromhex('8a86e8000000'))
fact('0x4cc5df CMP ECX,3 (list A holds 3)', raw(0x4cc5df, 3) == bytes.fromhex('83f903'))
# Box initial values: FLT_MAX for the minima, FLT_MIN (not -FLT_MAX) for the maxima.
q = [imm32(0x4ac355 + 8 * k, 4) for k in range(6)]
fact('0x4ac355..: query box init max,max,max,min,min,min', q == [FLT_MAX] * 3 + [FLT_MIN] * 3, [hex(v) for v in q])
q = [imm32(0x4abf54 + 8 * k, 4) for k in range(6)]
fact('0x4abf54..: pier box init max,max,max,min,min,min', q == [FLT_MAX] * 3 + [FLT_MIN] * 3, [hex(v) for v in q])
# Scene-object slots (vtable found by its +0xa8 = 0x41b020, OBJECTS.md 2.3).
vt = 0x62e6c8
fact('scene object vtbl 0x62e6c8: +0xa8 = 0x41b020', p.u32(vt + 0xa8) == 0x41b020)
fact('+0x68 -> 0x41aee0: FLD [ECX+0x88]; RET', p.u32(vt + 0x68) == 0x41aee0 and raw(0x41aee0, 7) == bytes.fromhex('d98188000000c3'))
fact('+0xd8 -> 0x41b0b0: MOV EAX,[ECX+0x13c]; RET', p.u32(vt + 0xd8) == 0x41b0b0 and raw(0x41b0b0, 7) == bytes.fromhex('8b813c010000c3'))
fact('0x41cffc: obj+0x88 := draw mesh (+0x11c) vtbl+0x20', raw(0x41cfee, 6) == bytes.fromhex('8b8e1c010000') and raw(0x41cffc, 9) == bytes.fromhex('ff5220d99e88000000'))
fact('mesh vtbl 0x63a248: +0x20 -> FLD [ECX+0x90]; +0x48 = 0x5506c0',
     raw(p.u32(0x63a248 + 0x20), 6) == bytes.fromhex('d98190000000') and p.u32(0x63a248 + 0x48) == 0x5506c0)
fact('0x5506c0 bound: box init +-FLT_MAX, radius FSTP [ESI+0x90]',
     imm32(0x5506cc, 4) == FLT_MAX and imm32(0x5506e8, 4) == 0xff7fffff and raw(0x550855, 6) == bytes.fromhex('d99e90000000'))
# Entry on_hit-like slot +0x1c: sets was_hit (+0x19).
fact('entry vtbl 0x633770 +0x1c -> MOV byte [ECX+0x19],1',
     raw(p.u32(0x633770 + 0x1c), 7) == bytes.fromhex('c6411901c20400'))
# The "already in the tail chain" test.
fact('0x4f4550: [ECX+0x1c0]->+4 +8, then 0x4f57c0', raw(0x4f4550, 12) == bytes.fromhex('8b81c00100008b40048d4808'))

bad = [f for f in facts if not f[1]]
for name, ok, got in facts:
    print(('ok   ' if ok else 'FAIL ') + name + (f'  {got}' if got != '' and not ok else ''))
print(f'{len(facts) - len(bad)} of {len(facts)} facts hold')
sys.exit(1 if bad else 0)
