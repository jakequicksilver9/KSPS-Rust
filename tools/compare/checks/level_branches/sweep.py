"""Linear-sweep kspsOLD.exe .text with capstone and find every [reg+0x268] access.

The Ghidra export has holes (e.g. 0x4e1620..0x4e2730, the camera update, has no
.asm), so scan.py alone misses reads. This sweep classifies each access by a
backward walk in the same instruction stream (up to 60 instructions, stopping
at a RET or an unconditional JMP) for the last write of the base register:
  level   - the register was loaded from [0x71bff4], or from [r+0x10] with r
            loaded from [0x71b80c] (the same object, 0x574166/0x574169)
  other   - some other source
Usage: py sweep.py [OUT_TSV]   (default .superpowers/lane/sweep.tsv)
Prints at most 40 lines.
"""
import os
import sys

import capstone
from capstone import x86

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from pe import PE  # noqa: E402

G, B = 0x71bff4, 0x71b80c


def text_range(p):
    # the first executable section is .text in this image
    s, sz, raw, rawsz = p.secs[0]
    return s, raw, rawsz


def sweep(p):
    s, raw, rawsz = text_range(p)
    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
    md.detail = True
    md.skipdata = True
    return list(md.disasm(p.b[raw:raw + rawsz], s))


def regname(md_insn, r):
    return md_insn.reg_name(r)


def writes(ins):
    """Registers the instruction writes (32-bit names)."""
    try:
        _, w = ins.regs_access()
    except Exception:
        return set()
    out = set()
    for r in w:
        n = ins.reg_name(r)
        n = {'al': 'eax', 'ah': 'eax', 'ax': 'eax', 'bl': 'ebx', 'bh': 'ebx', 'bx': 'ebx',
             'cl': 'ecx', 'ch': 'ecx', 'cx': 'ecx', 'dl': 'edx', 'dh': 'edx', 'dx': 'edx',
             'si': 'esi', 'di': 'edi', 'bp': 'ebp'}.get(n, n)
        out.add(n)
    if ins.mnemonic == 'call':
        out |= {'eax', 'ecx', 'edx'}
    return out


def source(ins_list, i, reg, depth=0):
    """Classify what reg holds at ins_list[i] by walking back."""
    for k in range(i - 1, max(-1, i - 60), -1):
        ins = ins_list[k]
        if ins.id == 0:
            return 'other', None
        if ins.mnemonic in ('ret', 'jmp', 'int3'):
            return 'other', None
        if reg in writes(ins):
            if ins.mnemonic == 'mov' and len(ins.operands) == 2:
                src = ins.operands[1]
                if src.type == x86.X86_OP_MEM and src.mem.base == 0 and src.mem.index == 0:
                    if src.mem.disp == G:
                        return 'level', ins.address
                    if src.mem.disp == B:
                        return 'B', ins.address
                if src.type == x86.X86_OP_MEM and src.mem.disp == 0x10 and src.mem.index == 0 and depth < 2:
                    base = ins.reg_name(src.mem.base)
                    t, _ = source(ins_list, k, base, depth + 1)
                    if t == 'B':
                        return 'level', ins.address
                if src.type == x86.X86_OP_REG and depth < 2:
                    return source(ins_list, k, ins.reg_name(src.reg), depth + 1)
            return 'other', ins.address
    return 'other', None


def main():
    lane = os.path.join(HERE, '..', '..', '..', '..', '.superpowers', 'lane')
    dst = sys.argv[1] if len(sys.argv) > 1 else os.path.join(lane, 'sweep.tsv')
    p = PE()
    ins = sweep(p)
    rows = []
    for i, x in enumerate(ins):
        if x.id == 0 or '0x268' not in x.op_str:
            continue
        for op in x.operands:
            if op.type == x86.X86_OP_MEM and op.mem.disp == 0x268 and op.mem.base and op.mem.index == 0:
                base = x.reg_name(op.mem.base)
                if base == 'esp':
                    continue
                kind, at = source(ins, i, base)
                rows.append((x.address, kind, f'{x.mnemonic} {x.op_str}', at))
    os.makedirs(os.path.dirname(os.path.abspath(dst)), exist_ok=True)
    with open(dst, 'w') as fh:
        for a, k, t, at in rows:
            fh.write(f'{a:08x}\t{k}\t{t}\t{at and hex(at)}\n')
    lv = [r for r in rows if r[1] == 'level']
    print(f'[reg+0x268] accesses (not esp): {len(rows)}; level-word: {len(lv)}')
    print(f'detail: {os.path.abspath(dst)}')


if __name__ == '__main__':
    main()
