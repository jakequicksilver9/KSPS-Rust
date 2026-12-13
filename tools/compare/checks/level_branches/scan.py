"""Find every read of the level word [*0x71bff4 + 0x268] in the Ghidra disassembly export.

Usage: py tools/compare/checks/level_branches/scan.py [DISASM_DIR] [OUT_TSV]
Default DISASM_DIR: <main checkout>/captures/re/disasm.
Prints at most 40 lines; writes one row per read (with the following
instructions, so a reader can see the compare) to OUT_TSV.

Method: a linear scan per function. A register "holds G" after
MOV reg,[0x0071bff4] and stops holding it when written again (or by a CALL for
EAX/ECX/EDX). A stack slot holds G after MOV [ESP/EBP+k],reg-holding-G. A read
is [reg+0x268] with reg holding G (or a register reloaded from a G slot).
Every other "+ 0x268]" is listed as "other" so nothing is silently dropped.
"""
import os, re, sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, '..', '..'))

def main_checkout():
    try:
        import dataroot  # tools/compare/dataroot.py
        for name in ('main_checkout', 'main_root', 'repo_root'):
            f = getattr(dataroot, name, None)
            if callable(f):
                return f()
    except Exception:
        pass
    return 'C:/Projs/KSPS'

LINE = re.compile(r'^([0-9a-f]{8})\s+[0-9a-f]+\s+(\S+)\s*([^;]*?)\s*(;.*)?$')
REGS = ['EAX', 'EBX', 'ECX', 'EDX', 'ESI', 'EDI', 'EBP']
SUB = {'AL': 'EAX', 'AH': 'EAX', 'AX': 'EAX', 'BL': 'EBX', 'BH': 'EBX', 'BX': 'EBX',
       'CL': 'ECX', 'CH': 'ECX', 'CX': 'ECX', 'DL': 'EDX', 'DH': 'EDX', 'DX': 'EDX',
       'SI': 'ESI', 'DI': 'EDI'}
G = '[0x0071bff4]'

def dest(mn, ops):
    if not ops or mn.startswith(('CMP', 'TEST', 'PUSH', 'J', 'F')):
        return None
    d = ops.split(',')[0].strip()
    d = SUB.get(d, d)
    return d if d in REGS else None

def parse(path):
    lines = []
    with open(path, encoding='utf-8', errors='replace') as fh:
        for raw in fh:
            m = LINE.match(raw.rstrip('\n'))
            if m:
                lines.append((m.group(1), m.group(2), m.group(3), m.group(4) or ''))
    return lines

JT = re.compile(r'^0x([0-9a-f]{8})$')


def follow(lines, i, maxn=24):
    """Summarise how the value read at lines[i] is used: compares, table bases, calls."""
    a, mn, ops, c = lines[i]
    uses = []
    m = re.match(r'(?:dword ptr )?\[E[A-Z]{2} \+ 0x268\],(\S+)$', ops)
    if mn == 'CMP' and m:
        uses.append(f'cmp {m.group(1)}')
        for x in lines[i + 1:i + 4]:
            if x[1].startswith('J') or x[1].startswith('SET'):
                uses.append(f'{x[1]} {x[2]}')
                break
        return '; '.join(uses)
    d = ops.split(',')[0].strip()
    if d not in REGS:
        return f'{mn} {ops}'
    live = {d}
    pushed = False
    for x in lines[i + 1:i + 1 + maxn]:
        xa, xm, xo, xc = x
        ref = re.search(r'ref (DAT_[0-9a-f]+|s_\w+|PTR_\w+)', xc)
        regs_in = set(re.findall(r'E[A-Z]{2}', xo))
        if xm == 'CMP' and xo.split(',')[0].strip() in live:
            uses.append(f'cmp {xo.split(",")[1].strip()}')
        elif xm.startswith('J') and uses and uses[-1].startswith('cmp'):
            uses.append(f'{xm} {xo}')
        elif xm == 'PUSH' and xo.strip() in live:
            uses.append('push')
            pushed = True
        elif xm == 'CALL':
            t = re.search(r'call (\w+)', xc)
            if pushed or ('ECX' in live and 'ECX' in (d,)):
                uses.append(f'arg-> {t.group(1) if t else xo}')
            pushed = False
            live -= {'EAX', 'ECX', 'EDX'}
        elif ref and regs_in & live:
            uses.append(f'idx {ref.group(1)} [{xo}]')
        elif xm in ('MOV', 'LEA', 'SHL', 'IMUL', 'ADD', 'SUB', 'MOVSX') and regs_in & live:
            dd = xo.split(',')[0].strip()
            if dd in REGS:
                live.add(dd)
            elif dd.startswith(('dword ptr', 'byte ptr')):
                uses.append(f'store {dd}')
        elif xm in ('MOV', 'LEA', 'XOR', 'POP') and xo.split(',')[0].strip() in live:
            live.discard(xo.split(',')[0].strip())
        if not live:
            break
        if xm in ('RET', 'JMP'):
            break
    return '; '.join(uses[:8])

B = '[0x0071b80c]'  # the app object; [*0x71b80c + 0x10] == *0x71bff4 (0x573dd0 stores both at 0x574166/0x574169)

def scan(fn, lines, this_tag=None):
    """Return (reads, methods). reads: [G+0x268] accesses; methods: {(callee, tag)}
    for calls made with ECX holding G or B. Registers and stack slots map to a tag."""
    regs, slots = ({'ECX': this_tag} if this_tag else {}), {}
    pending = {}
    out, methods = [], set()
    def merge(dst, src):
        for k, v in src.items():
            dst.setdefault(k, v)
    for i, (a, mn, ops, c) in enumerate(lines):
        if a in pending:
            r, sl = pending.pop(a)
            merge(regs, r)
            merge(slots, sl)
        mm = re.search(r'\[(E[A-Z]{2}) \+ 0x268\]', ops)
        if mm:
            hit = 'level' if regs.get(mm.group(1)) == 'G' else 'other'
            if ops.split(',')[0].strip().startswith(('dword ptr', 'byte ptr', 'float ptr')) and mn.startswith(('MOV', 'FST')):
                hit += '-write'
            ctx = ' | '.join(f'{x[0]} {x[1]} {x[2]}' for x in lines[i + 1:i + 9])
            out.append((fn, a, hit + (f'-this{this_tag}' if this_tag else ''), f'{mn} {ops}', ctx, follow(lines, i)))
        if mn.startswith('J'):
            t = JT.match(ops.strip())
            if t and t.group(1) > a:
                r0, s0 = pending.get(t.group(1), ({}, {}))
                merge(r0, regs)
                merge(s0, slots)
                pending[t.group(1)] = (r0, s0)
            if mn == 'JMP':
                regs, slots = {}, {}
            continue
        if mn == 'RET':
            regs, slots = {}, {}
            continue
        if mn == 'CALL':
            if regs.get('ECX'):
                t = re.search(r'call (FUN_[0-9a-f]{8})', c)
                if t:
                    methods.add((t.group(1), regs['ECX']))
            for r in ('EAX', 'ECX', 'EDX'):
                regs.pop(r, None)
            continue
        d = dest(mn, ops)
        if mn == 'MOV' and d and ops.split(',')[0].strip() == d:
            src = ops.split(',', 1)[1].strip()
            tag = None
            if G in src:
                tag = 'G'
            elif B in src:
                tag = 'B'
            else:
                m = re.match(r'dword ptr \[(E[A-Z]{2}) \+ 0x10\]$', src)
                if m and regs.get(m.group(1)) == 'B':
                    tag = 'G'
                m = re.match(r'dword ptr (\[E[SB]P \+ 0x[0-9a-f]+\])$', src)
                if m and m.group(1) in slots:
                    tag = slots[m.group(1)]
                if src in REGS and src in regs:
                    tag = regs[src]
            if tag:
                regs[d] = tag
            else:
                regs.pop(d, None)
            continue
        sm = re.match(r'dword ptr (\[E[SB]P \+ 0x[0-9a-f]+\]),(E[A-Z]{2})$', ops) if mn == 'MOV' else None
        if sm:
            if sm.group(2) in regs:
                slots[sm.group(1)] = regs[sm.group(2)]
            else:
                slots.pop(sm.group(1), None)
        if d:
            regs.pop(d, None)
    return out, methods

def load(src, cache):
    import pickle
    if os.path.exists(cache):
        with open(cache, 'rb') as fh:
            return pickle.load(fh)
    funcs = {}
    for f in sorted(os.listdir(src)):
        if f.endswith('.asm'):
            funcs[f[:-4]] = parse(os.path.join(src, f))
    with open(cache, 'wb') as fh:
        pickle.dump(funcs, fh)
    return funcs

def main():
    src = sys.argv[1] if len(sys.argv) > 1 else os.path.join(main_checkout(), 'captures', 're', 'disasm')
    lane = os.path.join(HERE, '..', '..', '..', '..', '.superpowers', 'lane')
    dst = sys.argv[2] if len(sys.argv) > 2 else os.path.join(lane, 'level_reads.tsv')
    os.makedirs(lane, exist_ok=True)
    # scratch cache of the parsed export (not tracked): delete it if the export changes
    funcs = load(src, os.path.join(lane, 'disasm_cache.pkl'))
    rows, methods = [], set()
    for fn, lines in funcs.items():
        r, m = scan(fn, lines)
        rows += r
        methods |= m
    # one level of methods: functions entered with ECX = G (this = the game object)
    done = set()
    frontier = set(methods)
    depth = 0
    while frontier and depth < 3:
        nxt = set()
        for fn, tag in sorted(frontier - done):
            done.add((fn, tag))
            if fn not in funcs:
                continue
            r, m = scan(fn, funcs[fn], this_tag=tag)
            rows += [x for x in r if x[2].startswith('level')]
            nxt |= m
        frontier, depth = nxt, depth + 1
    # a this-read overrides the plain-scan "other" for the same address
    lvl = {(x[0], x[1]) for x in rows if x[2].startswith('level')}
    rows = [x for x in rows if x[2].startswith('level') or (x[0], x[1]) not in lvl]
    seen, uniq = set(), []
    for x in rows:
        if (x[0], x[1]) not in seen:
            seen.add((x[0], x[1]))
            uniq.append(x)
    rows = sorted(uniq, key=lambda x: x[1])
    with open(dst, 'w', encoding='utf-8') as fh:
        for r in rows:
            fh.write('\t'.join(r) + '\n')
    kinds = {}
    for r in rows:
        kinds[r[2]] = kinds.get(r[2], 0) + 1
    reads = [r for r in rows if r[2].startswith('level') and 'write' not in r[2]]
    print(f'+0x268 accesses: {len(rows)}  by kind: {kinds}')
    print(f'methods entered with ECX = G or B: {len(done)}')
    print(f'level-word reads: {len(reads)} in {len({r[0] for r in reads})} functions')
    print(f'detail: {os.path.abspath(dst)}')

if __name__ == '__main__':
    main()
