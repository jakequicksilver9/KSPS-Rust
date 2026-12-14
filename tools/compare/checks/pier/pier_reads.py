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

# Frame order: the world update's player loop, then the manager update,
# whose pier check follows the drift sums and FUN_004ace80.
def call_to(va):
    b = raw(va, 5)
    return b[0] == 0xe8 and va + 5 + struct.unpack('<i', b[1:])[0]


fact('0x52832e CALL [EDX+4] (player loop), then 0x528349 CALL 0x4ab5e0',
     raw(0x52832e, 3) == bytes.fromhex('ff5204') and call_to(0x528349) == 0x4ab5e0)
fact('0x4ab690 CALL 0x4ace80 (when [+0xa0] == 0), then 0x4ab6b0 CALL 0x4abc10',
     call_to(0x4ab690) == 0x4ace80 and raw(0x4ab671, 6) == bytes.fromhex('8b88a0000000') and call_to(0x4ab6b0) == 0x4abc10)
# Radius fallback below 0.01: the collide object's +0x18, then vtbl+0x138.
fact('0x62e2cc = 0.01 (radius fallback threshold)', abs(p.f32(0x62e2cc) - 0.01) < 1e-6)
fact('0x4ac20e/0x4ac242 FCOMP [0x62e2cc]; 0x4ac237 CALL [EDX+0x18]; 0x4ac253 CALL [EAX+0x138]',
     raw(0x4ac20e, 6) == bytes.fromhex('d81dcce26200') and raw(0x4ac242, 6) == bytes.fromhex('d81dcce26200')
     and raw(0x4ac237, 3) == bytes.fromhex('ff5218') and raw(0x4ac253, 6) == bytes.fromhex('ff9038010000'))
fact('0x4abd4a/0x4abe71 FCOMP [0x62e2cc] (object and board in the check)',
     raw(0x4abd4a, 6) == bytes.fromhex('d81dcce26200') and raw(0x4abe71, 6) == bytes.fromhex('d81dcce26200'))
# The box records: pointer at collide+0x10, count (+0x24 - +0x20) / 0x24.
fact('0x4ac393 [EDI+0x20], 0x4ac39e [EDI+0x24], 0x4ac3a1 /0x24 magic, 0x4ac3bc [EDI+0x10]',
     raw(0x4ac393, 3) == bytes.fromhex('8b5f20') and raw(0x4ac39e, 3) == bytes.fromhex('8b4f24')
     and imm32(0x4ac3a1, 1) == 0x38e38e39 and raw(0x4ac3bc, 3) == bytes.fromhex('8b5710'))

# The active bit (6.0): getter, setter with the bit-18 condition, the three
# gates, and the setter's callers.
fact('0x41b020 getter: MOV EAX,[ECX+0x70]; SHR EAX,9; AND AL,1; RET',
     raw(0x41b020, 9) == bytes.fromhex('8b4170c1e8092401c3'))
fact('scene object vtbl+0xac = 0x425360 (setter)', p.u32(vt + 0xac) == 0x425360)
fact('0x42537a..0x425386: bit 18 of [ESI+0x18c] set -> no activation',
     raw(0x42537a, 14) == bytes.fromhex('8b8e8c010000c1e912f6c1017517'))
fact('0x425388 OR AH,2; 0x42538d store [ESI+0x70]; 0x425399 AND AH,0xFD',
     raw(0x425388, 3) == bytes.fromhex('80cc02') and raw(0x42538d, 3) == bytes.fromhex('894670')
     and raw(0x425399, 3) == bytes.fromhex('80e4fd'))
fact('gates 0x4abdfa, 0x4ac1f5, 0x4ab8df: CALL [EAX+0xa8]',
     all(raw(a, 6) == bytes.fromhex('ff90a8000000') for a in (0x4abdfa, 0x4ac1f5, 0x4ab8df)))
fact('setter(1): spawn 0x4b89df PUSH 1 / 0x4b89e3, and 0x4b7b79 / 0x4b7b7d',
     raw(0x4b89df, 10) == bytes.fromhex('6a018b11ff92ac000000') and raw(0x4b7b79, 10) == bytes.fromhex('6a018b11ff92ac000000'))
fact('setter(0): parser 0x4b8261 PUSH EBX(=0) / 0x4b8264, despawn 0x4b8b03 PUSH 0 / 0x4b8b16, 0x4b7c93 / 0x4b7c9a',
     raw(0x4b825f, 11) == bytes.fromhex('33db538bcdff92ac000000') and raw(0x4b8b03, 2) == bytes.fromhex('6a00')
     and raw(0x4b8b16, 6) == bytes.fromhex('ff92ac000000') and raw(0x4b7c93, 2) == bytes.fromhex('6a00')
     and raw(0x4b7c9a, 6) == bytes.fromhex('ff90ac000000'))
# Bit 18's writers: the debug visibility menu, and (not shown to be debug-only) the
# vtbl+0x58 mask setters; FUN_004206b0 keeps bits 0xc0f00 of +0x18c.
fact('0x576050 OR EAX,0x40000; 0x576057 AND EAX,0xfffbffff; 0x57605c store [ECX+0x18c]',
     raw(0x576050, 5) == bytes.fromhex('0d00000400') and raw(0x576057, 5) == bytes.fromhex('25fffffbff')
     and raw(0x57605c, 6) == bytes.fromhex('89818c010000'))
fact('FUN_00576010 is reached only through the menu vtable 0x63a880',
     p.u32(0x63a880) == 0x576010)
fact('0x575c98 fills the table 0x71b708 (menu page builder)', raw(0x575c98, 6) == bytes.fromhex('89b308b77100'))
fact('scene object vtbl+0x58 = 0x41ae30: OR [ECX+0x18c] with the caller mask',
     p.u32(vt + 0x58) == 0x41ae30 and raw(0x41ae3c, 10) == bytes.fromhex('8b918c0100000bd08991'))
fact('vtable 0x63a4c8 +0x58 = 0x570c30: OR [ECX+0x18c],EBP (0x570c40), then each child',
     p.u32(0x63a4c8 + 0x58) == 0x570c30 and raw(0x570c40, 6) == bytes.fromhex('09a98c010000'))
fact('FUN_004206b0 copies +0x18c except 0xc0f00 (0x4206e2, 0x4206f8), +0x70 bits 0x20080300 (0x4206bb)',
     raw(0x4206e2, 6) == bytes.fromhex('81e2fff0f3ff') and raw(0x4206f8, 5) == bytes.fromhex('0d000f0c00')
     and raw(0x4206bb, 6) == bytes.fromhex('81e200030820'))
# The spawn's count test (+0x10 != +0x20): once per reset.
fact('0x4b8906 MOV EAX,[ESI+0x10]; CMP EAX,[ESI+0x20] (spawn count)',
     raw(0x4b8906, 8) == bytes.fromhex('8b46108b4e203bc1'))

bad = [f for f in facts if not f[1]]
for name, ok, got in facts:
    print(('ok   ' if ok else 'FAIL ') + name + (f'  {got}' if got != '' and not ok else ''))
print(f'{len(facts) - len(bad)} of {len(facts)} facts hold')
sys.exit(1 if bad else 0)
