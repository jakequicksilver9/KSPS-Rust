"""Plan 10 L1: trick trials (TRICK.md 12.7, TUBE.md 13.8, plan 10 Task 2).

Phase 1 (not recorded): ride with the feedback steer for --hunt frames. Optional
helpers: --fill P (chance per grounded riding frame of a face pair, rotating through
--fill-rows, to fill the special meter by riding), --jump P (J held --jf frames and
released), --lip P (hard turn in zones 5/0xb). Every stop is classified as a start:
  ride   grounded mode-2 riding (0x4a/0x1c/0x3d/0x32), speed > --vmin, riding 15 stops on
  full   a ride start with the meter full byte P+0x1574 set
  hop    the first stop of 0x25 (after a J release)
  lip    the first stop of 0x12; lipok: with 0x45d = 1, 0x461 = 0, 0x460 = 0
  tube   mode 7 (state 0x4c), zone 9; tubefull: with the meter full
The kept starts (--keep per kind, spread out) are written to plan10_<out>_starts.snap.
Do not run trials from hop/lip starts: place() does not restore the animation track, and an
airborne start written back stays in 0x25 for ever (LIVE_NOTES, plan 10). Use --search12.
--starts-from F.snap (a starts file of THIS game session) skips the hunt.

Phase 2 (recorded, plan10_<out>.snap): every trial: 4 stops no keys, the start written
back (WRITTEN record), then its plan, recording every stop. A trial is KIND/PLAN:
tokens joined by '.', e.g. ride/J16.w6.r0x19.end
  J<n>      J held n frames, then released
  w<n>      n stops with no keys
  r<id>     tap trick row <id>'s keys (keys and window read from the install at run time):
            two keys with a window <= 7 frames: both in one frame for --tap frames;
            otherwise a tap of --tap frames per key with --gap frames between
  R<id>     as r, but the last key set stays held until the rider is grounded or crashes
  k<K+K>x<n> hold keys K (X keysyms) n frames
  H<id>x<n> hold all of row <id>'s keys together n frames (tube holds)
  end       no keys until --after stops after the first grounded or mode-3 stop
            (at most --frames stops in the trial)
--trials takes a comma list; --reps repeats each over the kept starts of its kind.
Keys: c SQUARE, f TRIANGLE, g CIRCLE, j CROSS, n/m L1/R1 (TRICK.md 2.1).

Extra regions (after snap_real's): `hook` (trickhook.HOOK_SIZE; zeros unless --hook):
the third-consume ring and the 0x320-byte dump at 0x52832e; `p10` (64 bytes): +0 u32
0x951b70; +4 u32 [*0x71bff4+0xa0]; +8, +0xc u32 [*0x71bff4+0x294], [+0x298];
+0x10 bytes 0x6be139, 0x6e28cf, 0x6e28d3, *(*0x71bea8+0x5d); +0x14 u32 0x6be130;
+0x18 f32 0x6ecf20; +0x1c u32 [0x6ed270]; +0x20 16 bytes 0x7119e0+0x3e+0x24 s (s the
+8 word, zeros when s > 31); +0x30 16 bytes [0x6ed270]+0x2c (zeros when null).

python3 tricks10.py --out seb_a --hunt 6000 --fill 0.02 --trials "ride/r0x3.end" [--hook]
"""
import argparse
import math
import os
import random
import struct
import sys

import common
import coverage_real
import snapshot

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
sys.path.insert(1, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
import gamectl  # noqa: E402
import snap_real  # noqa: E402
import trickhook  # noqa: E402

PAD_KEYS = {1: ["Up"], 2: ["Down"], 3: ["Left"], 4: ["Right"], 5: ["Up", "Left"],
            6: ["Up", "Right"], 7: ["Down", "Left"], 8: ["Down", "Right"], 9: ["g"],
            10: ["j"], 11: ["f"], 12: ["c"], 13: ["n"], 15: ["m"]}
PAD_NAMES = {"PAD_U": 1, "PAD_D": 2, "PAD_L": 3, "PAD_R": 4, "PAD_UL": 5, "PAD_UR": 6,
             "PAD_DL": 7, "PAD_DR": 8, "PAD_CIRCLE": 9, "PAD_CROSS": 10, "PAD_TRIANGLE": 11,
             "PAD_SQUARE": 12, "PAD_L1": 13, "PAD_R1": 15}
RIDING = (0x4A, 0x1C, 0x3D, 0x32)
P10_SIZE = 0x40
WORDS = [("181c", 0x181C, "i"), ("1827", 0x1827, "B"), ("1814", 0x1814, "i"),
         ("1818", 0x1818, "i"), ("1825", 0x1825, "B"), ("1826", 0x1826, "B"),
         ("15d8", 0x15D8, "B"), ("462", 0x462, "B"), ("19c8", 0x19C8, "B"),
         ("45d", 0x45D, "B"), ("461", 0x461, "B"), ("460", 0x460, "B"),
         ("1574", 0x1574, "B"), ("T1cc", 0xFF8, "i"), ("1974", 0x1974, "i"),
         ("1990", 0x1990, "i"), ("clip", 0x210, "h"), ("clip2", 0x216, "h")]

_ROWS = None


def rows():
    """{id: ([key codes], window)} from the installed TRICKDATA.DAT (run time only)."""
    global _ROWS
    if _ROWS is None:
        import st2
        with st2.Stash(os.path.join(gamectl.GAME_DIR, "Data", "SYSTEM.ST2")) as st:
            lines = st.read(st.find("TRICKDATA.DAT")).decode("latin1").splitlines()
        _ROWS = {}
        for i, ln in enumerate(lines):
            f = [x.strip() for x in ln.split(",")]
            if len(f) < 4:
                continue
            ks = [PAD_NAMES[x] for x in f[:3] if x in PAD_NAMES]
            try:
                _ROWS[i] = (ks, int(f[3]))
            except ValueError:
                pass
    return _ROWS


def row_steps(rid, tap, gap):
    """[(keys, frames)] for a row."""
    ks, win = rows()[rid]
    if len(ks) == 2 and win <= 7:
        return [(PAD_KEYS[ks[0]] + PAD_KEYS[ks[1]], tap)]
    out = []
    for i, k in enumerate(ks):
        if i:
            out.append(([], gap))
        out.append((PAD_KEYS[k], tap))
    return out


def read_p10(g):
    u = lambda a: struct.unpack("<I", g.read(a, 4))[0]
    b = bytearray(P10_SIZE)
    b[0:4] = g.read(0x951B70, 4)
    gs = u(0x71BFF4)
    s0 = 0xFFFFFFFF
    if gs:
        struct.pack_into("<3I", b, 4, u(gs + 0xA0), u(gs + 0x294), u(gs + 0x298))
        s0 = u(gs + 0x294)
    cheat = u(0x71BEA8)
    b[0x10] = g.read(0x6BE139, 1)[0]
    b[0x11] = g.read(0x6E28CF, 1)[0]
    b[0x12] = g.read(0x6E28D3, 1)[0]
    b[0x13] = g.read(cheat + 0x5D, 1)[0] if cheat else 0xFF
    b[0x14:0x18] = g.read(0x6BE130, 4)
    b[0x18:0x1C] = g.read(0x6ECF20, 4)
    sv = u(0x6ED270)
    struct.pack_into("<I", b, 0x1C, sv)
    if s0 < 32:
        b[0x20:0x30] = g.read(0x7119E0 + 0x3E + 0x24 * s0, 16)
    if sv:
        b[0x30:0x40] = g.read(sv + 0x2C, 16)
    return bytes(b)


ap = argparse.ArgumentParser()
ap.add_argument("--out", required=True)
ap.add_argument("--hook", action="store_true", help="trickhook on for the recorded phase")
ap.add_argument("--hunt", type=int, default=4000)
ap.add_argument("--starts-from", default=None)
ap.add_argument("--keep", type=int, default=6)
ap.add_argument("--fill", type=float, default=0.0)
ap.add_argument("--fill-rows", default="3,4,6,7,8")
ap.add_argument("--jump", type=float, default=0.0)
ap.add_argument("--lip", type=float, default=0.0)
ap.add_argument("--jf", type=int, default=16)
ap.add_argument("--trials", default="")
ap.add_argument("--on12", default="", help="triggered mode: comma list of plans (tokens as for a "
                "trial, without KIND/), run in turn on each qualifying 0x12 launch of a recorded ride")
ap.add_argument("--search12", default="", help="start kinds (e.g. full,ride) to search for a "
                "recipe (arrow k frames, then J jf frames) whose launch reaches 0x12 with 0x45d 1, "
                "0x461 0, 0x460 0 (dry, not recorded); each hit gives a start of kind KIND12, and "
                "a KIND12 trial runs the recipe, ?12, then its own plan")
ap.add_argument("--searchtube", default="", help="start kinds (z9, z9full) to search for a "
                "dry recipe that enters the tube (mode 7); hits give KIND12 starts as --search12")
ap.add_argument("--on-tube", action="store_true", help="triggered mode: the trigger is the "
                "first 0x4c stop (mode 7, zone 9) of a tube ride instead of a 0x12 launch")
ap.add_argument("--on-z9", action="store_true", help="triggered mode: the trigger is the first "
                "grounded riding stop in zone 9 (the curl) after a stop outside it")
ap.add_argument("--z9-yaw", type=float, default=0.0, help="--on-z9 driving aid: also need |yaw| >= this "
                "(the trigger is the first riding zone-9 stop meeting it)")
ap.add_argument("--z9-yaw-max", type=float, default=99.0, help="--on-z9: also need |yaw| <= this")
ap.add_argument("--tube-full", action="store_true", help="--on-tube and --on-z9: trigger only with the meter full")
ap.add_argument("--on12-any", action="store_true", help="any 0x12 launch qualifies")
ap.add_argument("--ride", type=int, default=30000, help="triggered mode: frames to ride at most")
ap.add_argument("--pre", type=int, default=30, help="triggered mode: stops recorded before a trial")
ap.add_argument("--climb", type=float, default=0.0, help="chance per fast riding frame of a 90-frame "
                "Up climb over the lip")
ap.add_argument("--reps", type=int, default=1)
ap.add_argument("--tap", type=int, default=2)
ap.add_argument("--gap", type=int, default=2)
ap.add_argument("--after", type=int, default=45)
ap.add_argument("--frames", type=int, default=400)
ap.add_argument("--max-records", type=int, default=6000, help="stop before ~240 MB")
ap.add_argument("--seed", type=int, default=1)
ap.add_argument("--vmin", type=float, default=5.0)
ap.add_argument("--z-target", type=float, default=5.8)
ap.add_argument("--x-min", type=float, default=-1.0)
ap.add_argument("--x-max", type=float, default=20.0)
ap.add_argument("--curl-xmin", type=float, default=None,
                help="hunt: let the rider run toward -x past x-min (into the curl of a left)")
a = ap.parse_args()
log = lambda *x: print(*x, flush=True)
path = os.path.join(common.CAPTURES, "plan10_%s.snap" % a.out)
spath = os.path.join(common.CAPTURES, "plan10_%s_starts.snap" % a.out)
for p_ in ([path] if a.trials or a.on12 else []) + ([] if a.starts_from or not a.hunt else [spath]):
    if os.path.exists(p_):
        raise SystemExit("exists: " + p_)
rows()


def P(s):
    return s.regions[0]


def word(s, o, t):
    return struct.unpack_from("<" + t, P(s), o)[0]


def words(s):
    return {n: word(s, o, t) for n, o, t in WORDS}


def st_md(s):
    return common.fld(s, "state"), common.fld(s, "mode")


def meter(s):
    return word(s, 0x1570, "f")


def riding(s):
    return (s.regions is not None and common.fld(s, "mode") == 2
            and common.fld(s, "state") in RIDING and not common.airborne(s))


lv = common.Live()
hook = None
extra = [bytes(trickhook.HOOK_SIZE), bytes(P10_SIZE)]
orig_stop = lv.rig.stop


def stop():
    s = orig_stop()
    if s.regions is not None:
        hk = trickhook.read(lv.rig.g) if hook else bytes(trickhook.HOOK_SIZE)
        s.regions = list(s.regions) + [hk, read_p10(lv.rig.g)]
    return s


lv.rig.stop = stop
REGIONS = snap_real.REGIONS + [("hook", trickhook.HOOK_SIZE), ("p10", P10_SIZE)]


class Full(Exception):
    """--max-records reached."""


class Rec(coverage_real.Recorder):
    def __init__(self, path, beach, notes):
        header = {"pe_timestamp": coverage_real.tap_real.PE_TIMESTAMP, "beach": beach,
                  "fixed_step": True,
                  "regions": [{"name": n, "size": z} for n, z in REGIONS],
                  "notes": snap_real.NOTES + " " + notes}
        self.w = snapshot.Writer(path, header)
        self.n = 0


DOC = __doc__.split("\n\n")[3].replace("\n", " ")

log("argv", " ".join(sys.argv))
try:
    lv.s = lv.rig.stop()
    log("beach", lv.beach, common.desc(lv.s), "surfer P+0x1598 %d" % word(lv.s, 0x1598, "i"),
        "p10", read_p10(lv.rig.g).hex())
    rng = random.Random(a.seed)
    starts = {}
    if a.starts_from:
        hdr, it = snapshot.read(a.starts_from)
        for r in it:
            kind = None
            S = type("S", (), {})()
            S.frame, S.flags, S.regions = r.frame, r.flags, r.regions
            starts.setdefault("all", []).append(S)
        names = [x for x in hdr["notes"].split("KINDS:")[1].split()]
        kinds = {}
        for S, k in zip(starts.pop("all"), names):
            kinds.setdefault(k, []).append(S)
        starts = kinds
        log("starts from", a.starts_from, {k: len(v) for k, v in starts.items()})
    elif a.hunt:
        steer = coverage_real.FeedbackSteer(z_target=a.z_target, x_min=a.x_min, x_max=a.x_max)
        fill_rows = [int(x, 0) for x in a.fill_rows.split(",")]
        cand = {k: [] for k in ("ride", "full", "hop", "lip", "lipok", "tube", "tubefull",
                                "z9", "z9full")}
        hist, plan, fi, prev = [], [], 0, None
        mmax = 0.0
        for i in range(a.hunt):
            s = lv.s
            hist.append(s)
            if s.regions is not None:
                st, md = st_md(s)
                pst = st_md(prev)[0] if prev is not None and prev.regions is not None else None
                if st == 0x25 and pst != 0x25:
                    cand["hop"].append(s)
                if st == 0x12 and pst != 0x12:
                    cand["lip"].append(s)
                    ok = P(s)[0x45D] == 1 and P(s)[0x461] == 0 and P(s)[0x460] == 0
                    if ok:
                        cand["lipok"].append(s)
                    log("  0x12 at hunt %d: 45d %d 461 %d 460 %d air clock %.3f est %.3f" % (
                        i, P(s)[0x45D], P(s)[0x461], P(s)[0x460], word(s, 0xD6C, "f"),
                        word(s, 0xD70, "f")))
                if md == 7 and st == 0x4C and common.fld(s, "zone") == 9:
                    cand["tubefull" if P(s)[0x1574] else "tube"].append(s)
                mmax = max(mmax, meter(s))
            if plan:
                keys = plan.pop(0)
            elif riding(s) and common.speed(s) > a.vmin and rng.random() < a.fill:
                steps = row_steps(fill_rows[fi % len(fill_rows)], a.tap, 4)
                fi += 1
                plan = [k for ks, n in steps for k in [ks] * n] + [[]] * 40
                keys = plan.pop(0)
            elif riding(s) and common.speed(s) > 6 and rng.random() < a.jump:
                plan = [["j"]] * a.jf + [[]] * 3
                keys = plan.pop(0)
            elif (riding(s) and common.fld(s, "zone") in (5, 0xB) and rng.random() < a.lip):
                k = [rng.choice(["Left", "Right"])] + (["c"] if rng.random() < 0.7 else [])
                plan = [k] * rng.randint(15, 45)
                keys = plan.pop(0)
            else:
                keys = steer.keys(s)
                if a.curl_xmin is not None and s.regions is not None and riding(s):
                    x = common.pos(s)[0]
                    if a.curl_xmin < x < a.x_min:
                        steer.direction = -1
            prev = s
            lv.step(keys)
            if i % 1000 == 0 and s.regions is not None:
                log("hunt %d %s meter %.3f full %d max %.3f" % (i, common.desc(s), meter(s),
                                                               P(s)[0x1574], mmax))
        hist.append(lv.s)
        for k in range(len(hist) - 16):
            s = hist[k]
            if riding(s) and common.speed(s) > a.vmin and all(riding(t) for t in hist[k + 1:k + 16]):
                cand["full" if P(s)[0x1574] else "ride"].append(s)
            if (riding(s) and common.fld(s, "zone") == 9 and k
                    and hist[k - 1].regions is not None and common.fld(hist[k - 1], "zone") != 9):
                cand["z9full" if P(s)[0x1574] else "z9"].append(s)
        log("hunt: meter max %.3f; candidates %s" % (mmax, {k: len(v) for k, v in cand.items()}))
        for kind, lst in cand.items():
            pick = []
            for s in lst:
                if all(abs(s.frame - t.frame) >= 60 for t in pick):
                    pick.append(s)
                if len(pick) == a.keep:
                    break
            if pick:
                starts[kind] = pick
        srec = Rec(spath, lv.beach, "plan10 starts (tricks10.py hunt): one record per start, "
                   "not consecutive. KINDS: " + " ".join(k for k, v in starts.items() for _ in v))
        for kind, lst in starts.items():
            for s in lst:
                srec.write(s)
                log("start %s %s meter %.3f full %d 45d %d 461 %d" % (
                    kind, common.desc(s), meter(s), P(s)[0x1574], P(s)[0x45D], P(s)[0x461]))
        srec.close()
        log("starts file", spath, srec.n)
    T = {}

    def do(keys):
        if not T.get("dry") and lv.rec.n >= a.max_records:
            raise Full()
        s = lv.step(keys, record=not T.get("dry"))
        T["n"] += 1
        r = lv.rec.n - 1 if not T.get("dry") else -1
        if s.regions is None:
            T["seq"].append("none")
            return
        st, md = st_md(s)
        tag = "%#x/%d" % (st, md)
        seq = T["seq"]
        if not seq or seq[-1][0] != tag:
            seq.append([tag, r, 1])
        else:
            seq[-1][2] += 1
        btn = s.inp[2]
        stk = (s.inp[0] < -0.4 and "L" or s.inp[0] > 0.4 and "R" or "",
               s.inp[1] < -0.4 and "U" or s.inp[1] > 0.4 and "D" or "")
        if btn & ~T["btn"] or (stk != T["stk"] and any(stk)):
            T["downs"].append("rec %d btn %#x stick %s st %#x air %d" % (
                r, btn, "".join(stk) or "-", st, common.airborne(s)))
        T["btn"], T["stk"] = btn, stk
        w = words(s)
        ch = ["%s %s->%s" % (k, T["w"][k], v) for k, v in w.items() if v != T["w"][k]]
        if ch:
            log("    rec %d %s air %d meter %.3f: %s" % (r, tag, common.airborne(s), meter(s),
                                                         ", ".join(ch)))
        T["w"] = w

    def run(keys, cnt, until_ground=False):
        for _ in range(cnt):
            if T["n"] >= a.frames:
                return
            do(keys)
            if until_ground and lv.s.regions is not None and (
                    not common.airborne(lv.s) or st_md(lv.s)[1] == 3):
                return

    def trial(spec, rep, S=None, dry=False):
        try:
            return trial_(spec, rep, S, dry)
        except Full:
            T["full"] = True
            log("  MAX RECORDS %d reached in %s rep %d: trial cut, no more trials" % (
                a.max_records, spec, rep))
            return False

    def trial_(spec, rep, S=None, dry=False):
        """Run one trial's plan from S written back, or (S None) from the current stop.
        dry: nothing recorded; returns whether every ?12 token was met."""
        toks = spec.split("/", 1)[1].split(".")
        T["dry"] = dry
        if S is not None:
            for _ in range(4):
                lv.step([])
            coverage_real.place(lv.rig.g, lv.rig.p, S.regions)
            lv.written = True
            lv.s = lv.rig.stop()
            if not dry:
                if lv.rec.n >= a.max_records:
                    raise Full()
                lv.record()
        s0 = lv.s
        first = lv.rec.n - 1 if not dry else -1
        h0 = trickhook.parse(s0.regions[-2])[0] if hook else 0
        log("TRIAL %s rep %d: rec %d start frame %d %s meter %.3f full %d 45d %d 461 %d 460 %d "
            "clock %.3f" % (spec, rep, first, S.frame if S is not None else s0.frame,
                            common.desc(s0), meter(s0), P(s0)[0x1574], P(s0)[0x45D],
                            P(s0)[0x461], P(s0)[0x460], word(s0, 0xD6C, "f")))
        T.update(n=0, seq=[], downs=[], btn=0, stk=("", ""), w=words(s0))
        after = None
        met = True
        for tok in toks:
            if not met:
                break
            if tok in ("?tube", "?tubeD"):
                met = False
                for _ in range(60 if tok == "?tubeD" else 40):
                    if lv.s.regions is not None and st_md(lv.s)[1] == 7:
                        met = True
                        log("    tube met at trial stop %d: state %#x meter %.3f full %d" % (
                            T["n"], st_md(lv.s)[0], meter(lv.s), P(lv.s)[0x1574]))
                        break
                    if lv.s.regions is not None and st_md(lv.s)[1] == 3:
                        break
                    do(["Down"] if tok == "?tubeD" else [])
                if not met:
                    log("    NOTUBE")
            elif tok == "?12":
                met = False
                for _ in range(90):
                    s = lv.s
                    if (s.regions is not None and st_md(s)[0] == 0x12 and P(s)[0x45D] == 1
                            and P(s)[0x461] == 0 and P(s)[0x460] == 0):
                        met = True
                        log("    0x12 met at trial stop %d: air clock %.3f est %.3f meter %.3f "
                            "full %d" % (T["n"], word(s, 0xD6C, "f"), word(s, 0xD70, "f"),
                                         meter(s), P(s)[0x1574]))
                        break
                    if s.regions is not None and st_md(s)[0] in (0x25, 0xC, 0x12, 0x54):
                        break
                    do([])
                if not met:
                    log("    NO12")
            elif tok.startswith("J"):
                run(["j"], int(tok[1:]))
                run([], 1)
            elif tok.startswith("w"):
                run([], int(tok[1:]))
            elif tok[0] in "rR":
                steps = row_steps(int(tok[1:], 0), a.tap, a.gap)
                for ks, cnt in steps:
                    run(ks, cnt)
                if tok[0] == "R":
                    run(steps[-1][0], a.frames, until_ground=True)
            elif tok.startswith("H"):
                rid, cnt = tok[1:].rsplit("x", 1)
                ks, _ = rows()[int(rid, 0)]
                run([k for c in ks for k in PAD_KEYS[c]], int(cnt))
            elif tok.startswith("k"):
                ks, cnt = tok[1:].split("x")
                run(ks.split("+"), int(cnt))
            elif tok == "end":
                while T["n"] < a.frames:
                    s = lv.s
                    if after is None and s.regions is not None and (
                            not common.airborne(s) and st_md(s)[0] not in (1, 0x25, 0xC, 0xB, 0x12, 0x23)
                            and st_md(s)[1] != 7 or st_md(s)[1] == 3):
                        after = T["n"]
                    if after is not None and T["n"] - after >= a.after:
                        break
                    do([])
            else:
                raise SystemExit("bad token " + tok)
        hk = ""
        if hook:
            hits, ring, _, _ = trickhook.parse(lv.s.regions[-2])
            k = min(hits - h0, len(ring))
            hk = " hook hits %d: %s" % (hits - h0, " ".join(
                "f%d id%d bl%#x esp%#x" % (f, e, b & 0xFF, sp) for f, e, b, sp in ring[len(ring) - k:]))
        if dry:
            return met
        for d in T["downs"]:
            log("    down", d)
        log("  RESULT %s rep %d recs %d-%d: %s%s%s" % (spec, rep, first, lv.rec.n - 1, " ".join(
            x if isinstance(x, str) else "%s@%d x%d" % tuple(x) for x in T["seq"]), hk,
            "" if met else " ABORTED (trigger not met)"))
        return met

    if a.trials or a.on12:
        if a.hook and not hook:
            hook = trickhook.TrickHook(lv.rig.g).__enter__()
        lv.rec = Rec(path, lv.beach, coverage_real.H_NOTE + (
            "plan10 L1 trick trials (tricks10.py): %s Trials (names, starts, keys per "
            "record, states, words) in the .log. Hook %s.%s" % (
                DOC, "on" if hook else "off", "" if not a.on12 else
                " Triggered mode: a recorded feedback ride (lip turns %g, climbs %g); --pre "
                "stops before each trial are recorded; a trial starts on the first 0x12 stop "
                "of a launch%s, with no write." % (a.lip, a.climb, "" if a.on12_any else
                                                   " with 0x45d 1, 0x461 0, 0x460 0"))))
    recipes = {}
    if a.search12:
        for kind in a.search12.split(","):
            for si, S in enumerate(starts.get(kind, [])):
                for arrow in ("Left", "Right", "Left+Up", "Right+Up"):
                    for k in (10, 19, 30):
                        for jf in (8, 16, 30):
                            spec = "%s/k%sx%d.J%d.?12" % (kind, arrow, k, jf)
                            if trial(spec, 0, S, dry=True):
                                recipes.setdefault(kind, []).append((S, spec.split("/", 1)[1]))
                                log("RECIPE %s start %d frame %d: %s" % (kind, si, S.frame, spec))
                                break
                        if len(recipes.get(kind, [])) and recipes[kind][-1][0] is S:
                            break
                    if len(recipes.get(kind, [])) and recipes[kind][-1][0] is S:
                        break
        log("recipes", {k: len(v) for k, v in recipes.items()})
    if a.searchtube:
        for kind in a.searchtube.split(","):
            for si, S in enumerate(starts.get(kind, [])):
                for pre in ("?tubeD", "kRightx8.?tubeD", "kLeftx8.?tubeD", "kRightx16.?tubeD",
                            "kLeftx16.?tubeD", "w8.?tubeD", "w16.?tubeD"):
                    spec = "%s/%s" % (kind, pre)
                    if trial(spec, 0, S, dry=True):
                        recipes.setdefault(kind, []).append((S, pre))
                        log("RECIPE %s start %d frame %d: %s" % (kind, si, S.frame, spec))
                        break
        log("recipes", {k: len(v) for k, v in recipes.items()})
    if recipes:
        for kind, lst in recipes.items():
            for S, pre in lst:
                starts.setdefault(kind + "12", []).append(S)
                S.pre12 = pre
    if a.trials:
        trials = [t for t in a.trials.split(",") if t]
        for rep in range(a.reps):
            if T.get("full"):
                break
            for spec in trials:
                kind = spec.split("/", 1)[0]
                lst = starts.get(kind, [])
                if not lst:
                    log("SKIP %s: no %s start" % (spec, kind))
                    continue
                if T.get("full"):
                    break
                S = lst[rep % len(lst)]
                if kind.endswith("12"):
                    spec = kind + "/" + S.pre12 + "." + spec.split("/", 1)[1]
                trial(spec, rep, S)
    if a.on12:
        plans = [p for p in a.on12.split(",") if p]
        steer = coverage_real.FeedbackSteer(z_target=a.z_target, x_min=a.x_min, x_max=a.x_max)
        buf, plan, prev, k12, rng = [], [], None, 0, random.Random(a.seed)
        climb_n = 0
        for i in range(a.ride):
            if T.get("full") or lv.rec.n + a.pre + 1 >= a.max_records or k12 >= len(plans) * a.reps:
                break
            s = lv.s
            if s.regions is not None:
                st = st_md(s)[0]
                pst = st_md(prev)[0] if prev is not None and prev.regions is not None else None
                if a.on_z9:
                    def z9ok(q):
                        return (q is not None and q.regions is not None and riding(q)
                                and common.fld(q, "zone") == 9
                                and a.z9_yaw <= abs(common.yaw(q)) <= a.z9_yaw_max)
                    hit = (z9ok(s) and prev is not None and prev.regions is not None
                           and not z9ok(prev) and (P(s)[0x1574] or not a.tube_full))
                elif a.on_tube:
                    hit = (st_md(s)[1] == 7 and st == 0x4C and common.fld(s, "zone") == 9
                           and pst != 0x4C and (P(s)[0x1574] or not a.tube_full))
                else:
                    ok = a.on12_any or (P(s)[0x45D] == 1 and P(s)[0x461] == 0 and P(s)[0x460] == 0)
                    hit = st == 0x12 and pst != 0x12 and ok
                if hit:
                    for b in buf:
                        lv.record(b)
                    buf = []
                    lv.record(s)
                    trial(("z9/" if a.on_z9 else "tube/" if a.on_tube else "on12/") + plans[k12 % len(plans)], k12 // len(plans))
                    k12 += 1
                    prev, plan, climb_n = lv.s, [], 0
                    continue
            buf = (buf + [s])[-a.pre:]
            if climb_n and not riding(s):
                climb_n = 0
            if plan:
                keys = plan.pop(0)
            elif climb_n:
                climb_n -= 1
                keys = ["Up"]
            elif riding(s) and common.speed(s) > a.vmin and rng.random() < a.fill:
                fr = [int(x, 0) for x in a.fill_rows.split(",")]
                steps = row_steps(fr[i % len(fr)], a.tap, 4)
                plan = [k for ks, n in steps for k in [ks] * n] + [[]] * 40
                keys = plan.pop(0)
            elif riding(s) and common.speed(s) > 8 and rng.random() < a.climb:
                climb_n = 90
                keys = ["Up"]
            elif riding(s) and common.fld(s, "zone") in (5, 0xB) and rng.random() < a.lip:
                k = [rng.choice(["Left", "Right"])] + (["c"] if rng.random() < 0.7 else [])
                plan = [k] * rng.randint(15, 45)
                keys = plan.pop(0)
            else:
                keys = steer.keys(s)
            prev = s
            lv.step(keys)
            if i % 2000 == 0:
                log("ride %d triggered %d records %d" % (i, k12, lv.rec.n))
    if lv.rec:
        log("SUMMARY %s: records %d" % (path, lv.rec.n))
finally:
    if hook:
        try:
            hook.off()
        except Exception as e:
            print("hook off:", e, flush=True)
    lv.close()
