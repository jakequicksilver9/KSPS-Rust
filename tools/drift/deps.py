"""Which crate:: modules each viewer module uses.  py tools/drift/deps.py
Names that are not a module (items defined in main.rs) are listed as main::name.
A leaf uses no other module and nothing from main."""
import re, sys
from pathlib import Path

SRC = Path(__file__).resolve().parents[2] / "crates" / "ksps-viewer" / "src"
mods = {}
for p in sorted(SRC.iterdir()):
    if p.is_dir():
        mods[p.name] = list(p.rglob("*.rs"))
    elif p.suffix == ".rs" and p.stem != "main":
        mods[p.stem] = [p]

def strip(t):
    t = re.sub(r"//[^\n]*", "", t)
    return t

def uses(files, me):
    out = set()
    for f in files:
        t = strip(f.read_text(encoding="utf-8"))
        # test modules in the same file still count
        for m in re.finditer(r"crate::(\{[^}]*\}|\w+(?:::\w+)?)", t):
            g = m.group(1)
            if g.startswith("{"):
                names = [n.strip().split("::")[0].split(" ")[0] for n in g[1:-1].split(",") if n.strip()]
            else:
                names = [g.split("::")[0]]
                second = g.split("::")[1] if "::" in g else None
            for n in names:
                if n in mods:
                    if n != me:
                        out.add(n)
                elif n:
                    out.add("main::" + n)
    return out

graph = {m: uses(f, m) for m, f in mods.items()}
for m, d in graph.items():
    print(f"{m:14} -> {', '.join(sorted(d)) or '(leaf)'}")
leaves = sorted(m for m, d in graph.items() if not d)
print("\nleaves:", ", ".join(leaves))
