#!/usr/bin/env python3
"""Headless Ghidra export of kspsOLD.exe: decompilation and disassembly as text.

    python tools/compare/ghidra_export.py            # first run: import + analyse + export
    python tools/compare/ghidra_export.py            # later runs: re-export from the saved project
    python tools/compare/ghidra_export.py --reanalyze   # throw the project away, start over
    python tools/compare/ghidra_export.py --named-only  # refresh only the functions the accounts
                                                        # name (index_named.tsv; ~1 min after analysis)

Run it from the main checkout: captures/re (shared, untracked) lives there and
the account docs it scans for names are the checkout's own.

How lanes use it (design 3.6)
-----------------------------
REA's Ghidra session is one shared instance; lanes must not queue on it. This
script runs once and leaves plain text under captures/re/ (untracked, under the
clean-room ignore), which any number of agents can grep in parallel:

    captures/re/decomp/FUN_<addr>.c     Ghidra's C for the function at <addr>
    captures/re/disasm/FUN_<addr>.asm   its instructions, one per line, with labels,
                                        referenced data/strings and call targets
    captures/re/index.tsv               addr, name, size, instrs, callers, callees,
                                        named (1 = an account names it), decomp ok
    captures/re/named.txt               the FUN_ names collected from the accounts
    captures/re/named_unresolved.txt    named addresses Ghidra could not make a function,
                                        with why (e.g. mid-instruction: a typo in an account)
    captures/re/headless.log            Ghidra's log of the last run

File names always use the entry address (lower-case, 8 hex digits, as the
accounts write it), even when Ghidra gave the function a library name; the real
name is in the file header and in index.tsv. Each file header lists callers and
callees, so a call graph walk is a chain of greps:

    rg -l "FUN_0040c7d0" captures/re/decomp         # who mentions it
    rg "^// callers" captures/re/decomp/FUN_0040c7d0.c
    rg -n "0x5e1c" captures/re/disasm               # who touches field +0x5e1c
    rg -n "DAT_006a" captures/re/decomp             # globals in a range
    awk -F'\\t' '$7==1' captures/re/index.tsv        # the functions accounts name

The export is auto-analysis only: no renames, types or comments from any
earlier interactive session. Names are Ghidra's defaults (FUN_, DAT_, LAB_),
which match the accounts. Addresses the accounts name that auto-analysis did
not make into functions are created as functions before the export (the index
marks them named=1 like the rest).

Requirements: Ghidra 12.x (from GHIDRA_HOME or GHIDRA_INSTALL_DIR, or --ghidra;
default C:/Users/jakeq/tools/ghidra_12.1.4_PUBLIC) and a JDK 21+ (JAVA_HOME, or the newest
C:/Program Files/Java/jdk-*). The Ghidra project lives in captures/re/project/
so re-exports skip the (minutes-long) analysis.
"""

import argparse
import glob
import os
import re
import shutil
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)
import dataroot  # noqa: E402

# The exe and captures/re come from dataroot (KSPS_GAME / KSPS_CAPTURES, else the main
# checkout); the Ghidra install from GHIDRA_HOME or GHIDRA_INSTALL_DIR, else this default.
DEFAULT_EXE = os.path.join(dataroot.game(), "kspsOLD.exe")
DEFAULT_OUT = os.path.join(dataroot.captures(), "re")
DEFAULT_GHIDRA = r"C:\Users\jakeq\tools\ghidra_12.1.4_PUBLIC"
PROJECT_NAME = "ksps"
PE_TIMESTAMP = 0x3F40DA1B

FUN_RE = re.compile(r"\bFUN_([0-9a-fA-F]{8})\b")

JAVA_SCRIPT = r"""
// Written by tools/compare/ghidra_export.py; regenerated on every run.
import ghidra.app.script.GhidraScript;
import ghidra.app.decompiler.*;
import ghidra.app.cmd.disassemble.DisassembleCommand;
import ghidra.program.model.address.*;
import ghidra.program.model.listing.*;
import ghidra.program.model.symbol.*;
import ghidra.program.model.mem.*;
import java.io.*;
import java.nio.file.*;
import java.util.*;

public class KspsExport extends GhidraScript {
    private String hex(Address a) { return String.format("%08x", a.getOffset()); }

    @Override
    public void run() throws Exception {
        String[] args = getScriptArgs();
        File out = new File(args[0]);
        Set<Long> named = new TreeSet<>();
        for (String line : Files.readAllLines(Paths.get(args[1]))) {
            line = line.trim();
            if (!line.isEmpty()) named.add(Long.parseLong(line, 16));
        }
        boolean namedOnly = args.length > 2 && args[2].equals("named");
        int timeout = args.length > 3 ? Integer.parseInt(args[3]) : 60;

        Listing listing = currentProgram.getListing();
        AddressSpace space = currentProgram.getAddressFactory().getDefaultAddressSpace();
        int created = 0;
        List<String> missing = new ArrayList<>();
        for (long off : named) {
            Address a = space.getAddress(off);
            if (getFunctionAt(a) != null) continue;
            Function inside = getFunctionContaining(a);
            if (listing.getInstructionAt(a) == null) {
                new DisassembleCommand(a, null, true).applyTo(currentProgram, monitor);
            }
            Function f = createFunction(a, null);
            if (f != null) { created++; continue; }
            if (inside == null) inside = getFunctionContaining(a);
            Instruction ci = listing.getInstructionContaining(a);
            String why = (ci != null && !ci.getAddress().equals(a))
                ? "	mid-instruction (" + ci.getAddress() + " " + ci + ")" : "	not code";
            if (inside != null) why += "	inside " + inside.getName();
            missing.add(String.format("%08x%s", off, why));
        }
        println("KspsExport: created " + created + " named functions; not creatable: " + missing);
        try (PrintWriter w = new PrintWriter(new FileWriter(new File(out, "named_unresolved.txt")))) {
            for (String m : missing) w.println(m);
        }

        File decompDir = new File(out, "decomp");
        File disasmDir = new File(out, "disasm");
        decompDir.mkdirs();
        disasmDir.mkdirs();

        DecompInterface ifc = new DecompInterface();
        DecompileOptions opts = new DecompileOptions();
        ifc.setOptions(opts);
        ifc.toggleCCode(true);
        ifc.toggleSyntaxTree(false);
        ifc.setSimplificationStyle("decompile");
        if (!ifc.openProgram(currentProgram)) throw new Exception("decompiler: " + ifc.getLastMessage());

        PrintWriter index = new PrintWriter(new FileWriter(new File(out, namedOnly ? "index_named.tsv" : "index.tsv")));
        index.println("addr\tname\tsize\tinstrs\tcallers\tcallees\tnamed\tdecomp_ok");
        int n = 0, ok = 0;
        FunctionIterator it = listing.getFunctions(true);
        while (it.hasNext() && !monitor.isCancelled()) {
            Function f = it.next();
            if (f.isExternal()) continue;
            Address entry = f.getEntryPoint();
            boolean isNamed = named.contains(entry.getOffset());
            if (namedOnly && !isNamed) continue;
            String id = "FUN_" + hex(entry);

            Set<Function> callers = f.getCallingFunctions(monitor);
            Set<Function> callees = f.getCalledFunctions(monitor);
            StringBuilder hdr = new StringBuilder();
            hdr.append("// ").append(id).append("  name=").append(f.getName())
               .append("  entry=0x").append(hex(entry))
               .append("  body=").append(f.getBody().getMinAddress()).append("..").append(f.getBody().getMaxAddress())
               .append("  size=").append(f.getBody().getNumAddresses())
               .append(isNamed ? "  named-in-accounts" : "")
               .append(f.isThunk() ? "  thunk" : "").append("\n");
            hdr.append("// signature: ").append(f.getPrototypeString(false, false)).append("\n");
            hdr.append("// callers (").append(callers.size()).append("):");
            for (Function c : callers) hdr.append(" ").append(c.getName()).append("@").append(hex(c.getEntryPoint()));
            hdr.append("\n// callees (").append(callees.size()).append("):");
            for (Function c : callees) hdr.append(" ").append(c.getName()).append("@").append(hex(c.getEntryPoint()));
            hdr.append("\n");

            // Decompilation.
            boolean dok = false;
            String c;
            DecompileResults res = ifc.decompileFunction(f, timeout, monitor);
            if (res != null && res.decompileCompleted() && res.getDecompiledFunction() != null) {
                c = res.getDecompiledFunction().getC();
                dok = true;
                ok++;
            } else {
                c = "// DECOMPILE FAILED: " + (res == null ? "null" : res.getErrorMessage()) + "\n";
            }
            try (PrintWriter w = new PrintWriter(new FileWriter(new File(decompDir, id + ".c")))) {
                w.print(hdr);
                w.print("\n");
                w.print(c);
            }

            // Disassembly.
            int ninstr = 0;
            try (PrintWriter w = new PrintWriter(new FileWriter(new File(disasmDir, id + ".asm")))) {
                w.print(hdr.toString().replace("// ", "; "));
                w.print("\n");
                InstructionIterator ii = listing.getInstructions(f.getBody(), true);
                while (ii.hasNext()) {
                    Instruction ins = ii.next();
                    Address a = ins.getAddress();
                    Symbol lab = getSymbolAt(a);
                    if (lab != null && !a.equals(entry)) w.println(lab.getName() + ":");
                    StringBuilder bytes = new StringBuilder();
                    try {
                        for (byte b : ins.getBytes()) bytes.append(String.format("%02x", b & 0xff));
                    } catch (MemoryAccessException e) { bytes.append("??"); }
                    StringBuilder refs = new StringBuilder();
                    for (Reference r : ins.getReferencesFrom()) {
                        Address to = r.getToAddress();
                        if (!to.isMemoryAddress()) continue;
                        RefType rt = r.getReferenceType();
                        if (rt.isFlow() && !rt.isCall()) continue;  // jumps: target is in the operand
                        Function tf = getFunctionAt(to);
                        Symbol s = getSymbolAt(to);
                        String nm = tf != null ? tf.getName() : (s != null ? s.getName() : "0x" + hex(to));
                        refs.append(" ").append(rt.isCall() ? "call " : (rt.isWrite() ? "w " : (rt.isRead() ? "r " : "ref "))).append(nm);
                        Data d = getDataAt(to);
                        if (d != null && d.hasStringValue()) {
                            String sv = String.valueOf(d.getValue()).replace("\n", "\\n").replace("\r", "\\r");
                            if (sv.length() > 80) sv = sv.substring(0, 80) + "...";
                            refs.append(" \"").append(sv).append("\"");
                        }
                    }
                    w.println(String.format("%s  %-20s %s%s", hex(a), bytes, ins.toString(),
                        refs.length() > 0 ? "    ;" + refs : ""));
                    ninstr++;
                }
            }

            index.println(hex(entry) + "\t" + f.getName() + "\t" + f.getBody().getNumAddresses() + "\t" + ninstr
                + "\t" + callers.size() + "\t" + callees.size() + "\t" + (isNamed ? 1 : 0) + "\t" + (dok ? 1 : 0));
            n++;
            if (n % 500 == 0) println("KspsExport: " + n + " functions");
        }
        index.close();
        ifc.dispose();
        println("KspsExport: exported " + n + " functions, " + ok + " decompiled");
    }
}
"""


def collect_named(repo):
    """FUN_ addresses named anywhere in the accounts (tools/compare/*.md, docs/**/*.md)."""
    paths = glob.glob(os.path.join(repo, "tools", "compare", "*.md"))
    paths += glob.glob(os.path.join(repo, "docs", "**", "*.md"), recursive=True)
    found = set()
    for p in paths:
        with open(p, encoding="utf-8", errors="replace") as f:
            found.update(m.lower() for m in FUN_RE.findall(f.read()))
    return sorted(found)


def find_java_home():
    if os.environ.get("JAVA_HOME"):
        return os.environ["JAVA_HOME"]
    cands = sorted(glob.glob(r"C:\Program Files\Java\jdk-*"))
    good = []
    for c in cands:
        m = re.search(r"jdk-(\d+)", c)
        if m and int(m.group(1)) >= 21 and os.path.exists(os.path.join(c, "bin", "javac.exe")):
            good.append((int(m.group(1)), c))
    return max(good)[1] if good else None


def check_exe(path):
    import struct
    with open(path, "rb") as f:
        d = f.read(4096)
    o = struct.unpack_from("<I", d, 0x3C)[0]
    ts = struct.unpack_from("<I", d, o + 8)[0]
    if ts != PE_TIMESTAMP:
        print(f"warning: {path} PE timestamp {ts:#x}, expected {PE_TIMESTAMP:#x}", file=sys.stderr)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--exe", default=DEFAULT_EXE)
    ap.add_argument("--out", default=DEFAULT_OUT)
    ap.add_argument("--ghidra", default=(os.environ.get("GHIDRA_HOME")
                                         or os.environ.get("GHIDRA_INSTALL_DIR") or DEFAULT_GHIDRA))
    ap.add_argument("--reanalyze", action="store_true", help="delete the saved project and re-import")
    ap.add_argument("--named-only", action="store_true", help="export only functions the accounts name")
    ap.add_argument("--timeout", type=int, default=60, help="decompiler seconds per function")
    a = ap.parse_args()

    check_exe(a.exe)
    out = os.path.abspath(a.out)
    os.makedirs(out, exist_ok=True)
    proj = os.path.join(out, "project")
    scripts = os.path.join(out, "scripts")
    os.makedirs(scripts, exist_ok=True)

    named = collect_named(REPO)
    named_path = os.path.join(out, "named.txt")
    with open(named_path, "w") as f:
        f.write("".join(n + "\n" for n in named))
    with open(os.path.join(scripts, "KspsExport.java"), "w") as f:
        f.write(JAVA_SCRIPT)
    print(f"{len(named)} FUN_ names collected from the accounts -> {named_path}")

    if a.reanalyze:
        # Fresh analysis: drop the project and the old export (function bounds may move).
        shutil.rmtree(proj, ignore_errors=True)
        for sub in ("decomp", "disasm"):
            shutil.rmtree(os.path.join(out, sub), ignore_errors=True)
    os.makedirs(proj, exist_ok=True)

    headless = os.path.join(a.ghidra, "support", "analyzeHeadless.bat" if os.name == "nt" else "analyzeHeadless")
    if not os.path.exists(headless):
        sys.exit(f"analyzeHeadless not found under {a.ghidra} (set --ghidra or GHIDRA_INSTALL_DIR)")
    env = dict(os.environ)
    jh = find_java_home()
    if jh:
        env["JAVA_HOME"] = jh
        env["PATH"] = os.path.join(jh, "bin") + os.pathsep + env.get("PATH", "")

    have_project = os.path.exists(os.path.join(proj, PROJECT_NAME + ".gpr"))
    cmd = [headless, proj, PROJECT_NAME]
    if have_project:
        cmd += ["-process", os.path.basename(a.exe), "-noanalysis"]
    else:
        cmd += ["-import", a.exe, "-overwrite"]
    cmd += ["-scriptPath", scripts,
            "-postScript", "KspsExport.java", out, named_path,
            "named" if a.named_only else "all", str(a.timeout),
            "-log", os.path.join(out, "headless.log"),
            "-scriptlog", os.path.join(out, "script.log")]
    print("running:", " ".join(f'"{c}"' if " " in c else c for c in cmd))
    t0 = time.time()
    r = subprocess.run(cmd, env=env, stdin=subprocess.DEVNULL,
                       stdout=open(os.path.join(out, "headless.out"), "w"), stderr=subprocess.STDOUT)
    print(f"analyzeHeadless exit {r.returncode} after {time.time() - t0:.0f}s (output: {out}/headless.out)")
    idx = os.path.join(out, "index_named.tsv" if a.named_only else "index.tsv")
    if r.returncode != 0 or not os.path.exists(idx):
        sys.exit(1)
    rows = open(idx).read().splitlines()[1:]
    got = {row.split("\t")[0] for row in rows}
    lost = [n for n in named if n not in got]
    print(f"{len(rows)} functions exported; {sum(r.split(chr(9))[7] == '1' for r in rows)} decompiled; "
          f"{len(named) - len(lost)}/{len(named)} named present")
    if lost:
        print("named but not exported (named_unresolved.txt):", " ".join(lost))


if __name__ == "__main__":
    main()
