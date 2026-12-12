"""List every IDirect3DDevice8::SetRenderState call site (vtable +0xc8) in the
static binary whose state argument is a depth, stencil or blend state, with the
pushed value. Static analysis only; finds the binary through wavemesh/pe.py.

usage: py zstates.py [--all] [--range LO HI]   (hex addresses)
Detail goes to .superpowers/lane/zstates.txt; stdout is capped at 40 lines.
"""
import os, struct, sys
import capstone

STATES = {7: "ZENABLE", 14: "ZWRITEENABLE", 15: "ALPHATESTENABLE", 19: "SRCBLEND",
          20: "DESTBLEND", 22: "CULLMODE", 23: "ZFUNC", 24: "ALPHAREF", 25: "ALPHAFUNC",
          27: "ALPHABLENDENABLE", 47: "ZBIAS", 52: "STENCILENABLE", 53: "STENCILFAIL",
          54: "STENCILZFAIL", 55: "STENCILPASS", 56: "STENCILFUNC", 57: "STENCILREF",
          58: "STENCILMASK", 59: "STENCILWRITEMASK", 168: "COLORWRITEENABLE", 171: "BLENDOP"}
DEPTH = {7, 14, 23, 47, 52, 53, 54, 55, 56, 57, 58, 59}


sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "wavemesh"))
from pe import exe_path  # noqa: E402  (tools/compare/checks/wavemesh/pe.py)


def game_exe():
    return exe_path()


def text_section(data):
    pe = struct.unpack_from("<I", data, 0x3c)[0]
    nsec = struct.unpack_from("<H", data, pe + 6)[0]
    optsz = struct.unpack_from("<H", data, pe + 20)[0]
    base = struct.unpack_from("<I", data, pe + 24 + 28)[0]
    sec = pe + 24 + optsz
    for i in range(nsec):
        name = data[sec:sec + 8].rstrip(b"\0")
        vsz, va, rsz, rptr = struct.unpack_from("<IIII", data, sec + 8)
        if name == b".text":
            return base + va, data[rptr:rptr + rsz]
        sec += 40
    raise SystemExit("no .text")


def main():
    want_all = "--all" in sys.argv
    lo, hi = 0, 1 << 32
    if "--range" in sys.argv:
        i = sys.argv.index("--range")
        lo, hi = int(sys.argv[i + 1], 16), int(sys.argv[i + 2], 16)
    data = open(game_exe(), "rb").read()
    va, code = text_section(data)
    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
    md.skipdata = True
    window, rows, total, states = [], [], 0, set()
    for ins in md.disasm(code, va):
        window.append(ins)
        if len(window) > 10:
            window.pop(0)
        if ins.mnemonic == "call" and ins.op_str.endswith("+ 0xc8]") and lo <= ins.address < hi:
            if not any("[0xb7cf24]" in w.op_str for w in window):
                continue  # not the D3D device (C++ UI methods share the slot)
            pushes = [w.op_str for w in window[:-1] if w.mnemonic == "push"][-3:]
            if len(pushes) < 3:
                continue
            total += 1
            val, st = pushes[0], pushes[1]
            try:
                sti = int(st, 16) if st.startswith("0x") else int(st)
            except ValueError:
                sti = None
            name = STATES.get(sti, st if sti is None else str(sti))
            states.add(sti if sti is not None else "reg:" + st)
            if want_all or sti in DEPTH or sti is None:
                rows.append(f"{ins.address:08x} {name:18s} = {val}")
    out = os.path.join(os.path.dirname(__file__), "..", "..", "..", "..",
                       ".superpowers", "lane", "zstates.txt")
    with open(out, "w") as f:
        f.write("\n".join(rows) + "\n")
    print(f"device SetRenderState sites: {total}; states: "
          + " ".join(str(x) for x in sorted(states, key=str)))
    print("ZBIAS(47) set: %s; any STENCIL(52..59) set: %s" % (
        47 in states, any(k in states for k in range(52, 60))))
    for r in rows[:36]:
        print(r)
    if len(rows) > 36:
        print(f"... {len(rows)} rows, see {os.path.normpath(out)}")


if __name__ == "__main__":
    main()
