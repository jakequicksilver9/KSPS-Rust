"""Disassemble kspsOLD.exe at a VA (capstone): python disasm.py VA [count]."""
import sys

import capstone

import pe


def dis(va, count=40, im=None):
    im = im or pe.Image()
    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
    out = []
    for ins in md.disasm(im.read(va, count * 8), va):
        out.append("%08x  %-8s %s" % (ins.address, ins.mnemonic, ins.op_str))
        if len(out) >= count:
            break
    return out


if __name__ == "__main__":
    print("\n".join(dis(int(sys.argv[1], 16), int(sys.argv[2]) if len(sys.argv) > 2 else 40)))
