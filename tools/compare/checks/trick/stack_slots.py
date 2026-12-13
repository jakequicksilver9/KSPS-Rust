"""TRICK.md 12.2: which stack dword the three-key rows' third consume reads.

FUN_004f15c0 consumes the low byte of [ESP + 0x48 + 4*id] (0x4f1a99..0x4f1a9d)
instead of the saved third key. This script derives, from the Ghidra export's
disassembly (captures/re/disasm, written by tools/compare/ghidra_export.py),
the stack depth at each step of the call chain

  FUN_005279f0 --(0x52832e, vtable 0x633880 slot 1)--> FUN_004cc3d0
    --(0x4cc4de)--> FUN_004f1c30 --(0x4f1c41)--> FUN_004f1210
                                 --(0x4f1c48)--> FUN_004f15c0

and lists, for every row id 0..94, the dword the read lands on, and which
instructions of FUN_005279f0 before the call write the slots ids >= 19 read.
The ESP tracker follows the control-flow graph (jumps and fall-through),
counts PUSH/POP/SUB/ADD ESP, and pops a call's arguments by the callee's
RET imm (direct calls) or, for a call followed by ADD ESP, by the caller.
A merge with two different depths is reported as a conflict.

Usage: python stack_slots.py [--detail FILE]
Prints at most 40 lines; detail (every id) to .superpowers/lane/stack_slots.txt.
"""
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(os.path.dirname(HERE)))   # tools/compare
import dataroot  # noqa: E402

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(HERE))))
DIS = os.path.join(dataroot.captures(), "re", "disasm")
_ret = {}


def ret_imm(addr):
    if addr in _ret:
        return _ret[addr]
    p = os.path.join(DIS, "FUN_%08x.asm" % addr)
    r = None
    if os.path.exists(p):
        for line in open(p):
            m = re.search(r"\bRET(?: 0x([0-9a-f]+))?\s*$", line.split(";")[0].rstrip())
            if m:
                r = int(m.group(1), 16) if m.group(1) else 0
                break
    _ret[addr] = r
    return r


def load(fn):
    ins = []
    for line in open(os.path.join(DIS, fn)):
        if re.match(r"^[0-9a-f]{8} ", line):
            ins.append((int(line[:8], 16), line[31:].split(";")[0].strip()))
    return ins


def effect(ins, i, esp, pending):
    t = ins[i][1]
    if t.startswith("PUSH"):
        return esp - 4, pending + 4
    if t.startswith("POP"):
        return esp + 4, max(0, pending - 4)
    m = re.match(r"SUB ESP,0x([0-9a-f]+)$", t)
    if m:
        return esp - int(m.group(1), 16), pending
    m = re.match(r"ADD ESP,0x([0-9a-f]+)$", t)
    if m:
        n = int(m.group(1), 16)
        return esp + n, max(0, pending - n)
    if t.startswith("CALL"):
        m = re.match(r"CALL 0x([0-9a-f]+)$", t)
        r = ret_imm(int(m.group(1), 16)) if m else None
        if r is None or r == 0:
            for j in range(i + 1, min(i + 6, len(ins))):
                tj = ins[j][1]
                if tj.startswith("ADD ESP"):
                    return esp, pending                  # cdecl: the caller pops
                if tj.split()[0] in ("CALL", "RET", "PUSH", "POP") or tj.startswith("J"):
                    break
        pop = pending if r is None else r
        return esp + pop, max(0, pending - pop)
    return esp, pending


def track(fn, prologue_end):
    """ESP (relative to the entry ESP, the return address at 0) before each
    instruction; pushes up to prologue_end are saves, not arguments."""
    ins = load(fn)
    idx = {a: i for i, (a, _) in enumerate(ins)}
    st = {0: (0, 0)}
    work = [0]
    conflicts = []
    while work:
        i = work.pop()
        esp, pend = st[i]
        a, t = ins[i]
        e2, p2 = effect(ins, i, esp, pend)
        if a <= prologue_end:
            p2 = 0
        succ = []
        m = re.match(r"(J[A-Z]+) 0x([0-9a-f]+)$", t)
        if m:
            tgt = int(m.group(2), 16)
            if tgt in idx:
                succ.append(idx[tgt])
            if m.group(1) != "JMP":
                succ.append(i + 1)
        elif not (t.startswith("RET") or t.startswith("JMP")):
            succ.append(i + 1)
        for s in succ:
            if s >= len(ins):
                continue
            if s in st:
                if st[s][0] != e2:
                    conflicts.append((ins[s][0], st[s][0], e2))
                continue
            st[s] = (e2, p2)
            work.append(s)
    return ins, st, conflicts


def esp_at(fn, prologue_end, addr):
    ins, st, conf = track(fn, prologue_end)
    for i, (a, _) in enumerate(ins):
        if a == addr:
            return st[i][0] if i in st else None, conf, ins, st
    raise KeyError(hex(addr))


def main():
    args = sys.argv[1:]
    detail = os.path.join(REPO, ".superpowers", "lane", "stack_slots.txt")
    if "--detail" in args:
        detail = args[args.index("--detail") + 1]
    if not os.path.isdir(DIS):
        print("stack_slots: no Ghidra export at %s (run tools/compare/ghidra_export.py)" % DIS)
        return 1
    lines = []
    # FUN_004f15c0: ESP at the read (0x4f1a9d), entry-relative.
    e_read, c1, _, _ = esp_at("FUN_004f15c0.asm", 0x4f15d0, 0x4f1a9d)
    # FUN_004f1c30: ESP at its calls of FUN_004f1210 and FUN_004f15c0.
    e_1210, c2, _, _ = esp_at("FUN_004f1c30.asm", 0x4f1c30, 0x4f1c41)
    e_15c0, _, _, _ = esp_at("FUN_004f1c30.asm", 0x4f1c30, 0x4f1c48)
    # FUN_004cc3d0 (0x4cc3d0..0x4cc3ff) runs on into FUN_004cc400; the export
    # splits them. Pushes: ESI (0x4cc3d0), EBX (0x4cc3ff), EDI (0x4cc400).
    e_cc = -0xc                              # after the three pushes
    e_call_cc = e_cc - 4                     # PUSH EDI (h) at 0x4cc4d7, then the call
    # FUN_005279f0: ESP at 0x52832e (after PUSH EAX = h at 0x52832d).
    e_w, c3, ins, st = esp_at("FUN_005279f0.asm", 0x527a2a, 0x52832e)
    lines.append("FUN_004f15c0 ESP at 0x4f1a9d: E%+#x (conflicts %d); the read is E%+#x + 4*id"
                 % (e_read, len(c1), e_read + 0x48))
    lines.append("FUN_004f1c30 ESP at its calls 0x4f1c41/0x4f1c48: %+#x/%+#x (conflicts %d): "
                 "FUN_004f1210 and FUN_004f15c0 share E" % (e_1210, e_15c0, len(c2)))
    lines.append("FUN_005279f0 ESP at 0x52832e: %+#x (conflicts %d)" % (e_w, len(c3)))
    # Entry-relative chain: E (FUN_004f15c0's entry) in FUN_005279f0's frame.
    e1 = e_call_cc - 4 + 0                   # FUN_004f1c30's entry, relative to FUN_004cc3d0's entry
    E_in_cc = e1 + e_15c0 - 4                # FUN_004f15c0's entry, relative to FUN_004cc3d0's entry
    cc_in_w = e_w - 4                        # FUN_004cc3d0's entry, relative to FUN_005279f0's entry
    E_in_w = cc_in_w + E_in_cc
    lines.append("E = FUN_004cc3d0 entry %+#x = FUN_005279f0 entry %+#x" % (E_in_cc, E_in_w))
    base = e_read + 0x48
    # slots ids >= 19 read inside FUN_005279f0's frame: writes before the call
    want = {}
    for rid in range(95):
        w = E_in_w + base + 4 * rid
        if -0x320 <= w < 0:
            want[-w] = rid
    writes = {}
    for i, (a, t) in enumerate(ins):
        if a >= 0x52832e or i not in st:
            continue
        esp = st[i][0]
        for m in re.finditer(r"\[ESP \+ 0x([0-9a-f]+)\]|\[ESP\]", t):
            x = int(m.group(1), 16) if m.group(1) else 0
            s = -(esp + x)
            if s in want and (t.startswith("LEA") or (re.match(r"^(MOV|FSTP|FST|FISTP|AND|OR|XOR)\b", t)
                                                      and t.find("[ESP") < t.find(","))):
                writes.setdefault(want[s], []).append("%08x %s" % (a, t))
    unreached = sum(1 for i, (a, _) in enumerate(ins) if a < 0x52832e and i not in st)
    lines.append("FUN_005279f0 before the call: %d instructions not reached by the tracker "
                 "(the switch at 0x528024; checked by hand: they write only the byte at -0x308)" % unreached)
    os.makedirs(os.path.dirname(detail), exist_ok=True)
    with open(detail, "w") as out:
        for rid in range(95):
            w = E_in_w + base + 4 * rid
            where = "E%+#x" % (base + 4 * rid)
            if rid >= 19:
                where += " = FUN_005279f0 local %+#x" % w
            out.write("id %2d  %s  %s\n" % (rid, where, "; ".join(writes.get(rid, [])) or "-"))
    written = sorted(writes)
    lines.append("ids >= 19 whose slot FUN_005279f0 writes before the call: %s"
                 % ", ".join("%d (%s)" % (r, writes[r][0].split()[0]) for r in written))
    lines.append("every other id >= 19: not written by FUN_005279f0 before the call")
    lines.append("detail: %s" % detail)
    print("\n".join(lines[:40]))
    return 0


if __name__ == "__main__":
    sys.exit(main())
