"""N / M (Spin Left 0xbc / Spin Right 0xbf) pressed fresh in the air with no spin
controller active (plan 7, L1, Review Focus 4).

The 0xb/0xc arm FUN_004d6380 calls FUN_004c8070(.., 0, +-1) when the action is
held (FUN_004c8c80) and its edge read FUN_004c8ca0 -> FUN_005974f0 is nonzero:
so the key must go down in that state, not before it.

Each trial: S (record 0 of --start, a file of THIS game session) written back
(WRITTEN record), J held --jf frames, released, then no keys until the rider is
in the target state, airborne, with 0x1878 clear and at least --after frames into
it; then the key (n or m, optionally + an arrow) goes down for --hold frames
(or tapped: --hold 2), then no keys until 40 frames after touchdown.
Every frame is recorded. The log prints every mode-6 frame from 3 before the
press: state, buttons, 0x184c (count), 0x1858 (type), 0x1878 (active), 0x1854
(button clock), 0xdbc (air_spin), yaw.

python3 spinkeys.py --start F.snap --target 0xc --out seb_c
"""
import argparse
import os
import struct

import common
import coverage_real
import snapshot

ap = argparse.ArgumentParser()
ap.add_argument("--start", required=True)
ap.add_argument("--start-rec", type=int, default=0, help="take S from this record of --start")
ap.add_argument("--target", required=True, help="comma list of states, e.g. 0x25,0xc")
ap.add_argument("--out", required=True, help="captures/compare/plan7_spinkeys_<out>.snap")
ap.add_argument("--jf", type=int, default=16)
ap.add_argument("--after", default="0,6,12")
ap.add_argument("--keys", default="n,m,n+Left,m+Right")
ap.add_argument("--hold", default="40,2")
ap.add_argument("--max", type=int, default=400)
ap.add_argument("--cancel-j", type=int, default=0,
                help="in a target state with 0x1878 set, hold --cancel-key up to this many frames "
                     "(the 0xb/0xc arm clears a type-4 controller while action 0xcb, control 2 = "
                     "stick x, is nonzero), then let go")
ap.add_argument("--cancel-key", default="Left")
ap.add_argument("--any-controller", action="store_true",
                help="press whatever 0x1878 holds (do not wait for it to clear)")
a = ap.parse_args()
targets = {int(x, 0) for x in a.target.split(",")}
log = lambda *x: print(*x, flush=True)


def b(s, o):
    return s.regions[0][o]


def i32(s, o):
    return struct.unpack_from("<i", s.regions[0], o)[0]


def f32(s, o):
    return struct.unpack_from("<f", s.regions[0], o)[0]


path = os.path.join(common.CAPTURES, "plan7_spinkeys_%s.snap" % a.out)
if os.path.exists(path):
    raise SystemExit("exists: " + path)
_, it = snapshot.read(a.start)
for _k, r0 in enumerate(it):
    if _k == a.start_rec:
        break
S = type("S", (), {})()
S.regions = [r0.regions[n] for n, _ in __import__("snap_real").REGIONS]
lv = common.Live()
try:
    log("beach", lv.beach, "S from", a.start, "frame", r0.frame, "targets", sorted(targets))
    lv.rec = coverage_real.Recorder(path, lv.beach, coverage_real.H_NOTE + (
        "plan7 L1 spin keys (spinkeys.py): each trial starts with S (record 0 of %s, frame %d) "
        "written back (record %d), J %d frames, then N/M pressed in state(s) %s with 0x1878 clear; trial "
        "names and press records in the .log." % (os.path.basename(a.start), r0.frame, a.start_rec, a.jf,
                                                   a.target)))
    res = []
    for key in a.keys.split(","):
        for hold in [int(x) for x in a.hold.split(",")]:
            for after in [int(x) for x in a.after.split(",")]:
                name = "%s_h%d_a%d" % (key, hold, after)
                for _ in range(4):
                    lv.step([])
                coverage_real.place(lv.rig.g, lv.rig.p, S.regions)
                lv.written = True
                lv.s = lv.rig.stop()
                first = lv.rec.n
                lv.record()
                log("trial %s: record %d (frame %d)" % (name, first, lv.s.frame))
                n, inside, press_at, td, started, prev = 0, 0, None, None, None, lv.s
                cj, cj_log = 0, False
                flown = False            # touchdown = the first non-flight stop after a flight
                cnt0 = None
                while n < a.max:
                    if n < a.jf:
                        keys = ["j"]
                    elif press_at is not None and n < press_at + hold:
                        keys = key.split("+")
                    elif (a.cancel_j and press_at is None and prev.regions is not None
                          and common.fld(prev, "state") in targets and b(prev, 0x1878)
                          and cj < a.cancel_j and n > a.jf + 1):
                        keys = [a.cancel_key]
                        cj += 1
                        if not cj_log:
                            cj_log = True
                            log("  cancel key down to clear the controller at stop rec %d (type %d)" % (
                                lv.rec.n - 1, i32(prev, 0x1858)))
                    else:
                        keys = []
                    s = lv.step(keys, record=True)
                    n += 1
                    if s.regions is None:
                        continue
                    st, md = common.fld(s, "state"), common.fld(s, "mode")
                    if n > a.jf and press_at is None and td is None:
                        ok = (st in targets and common.airborne(s)
                              and (a.any_controller or not b(s, 0x1878)))
                        inside = inside + 1 if ok else 0
                        if ok and inside > after:
                            press_at = n         # the key is down in the next step
                            cnt0 = (i32(s, 0x184c), i32(s, 0x1858))
                            log("  press at stop rec %d: st %#x 1878 %d cnt %d type %d" % (
                                lv.rec.n - 1, st, b(s, 0x1878), cnt0[0], cnt0[1]))
                    if md == 6 and press_at is not None and n >= press_at - 2 and td is None:
                        log("    rec %d st %#x btn %#x cnt %d type %d act %d bclk %.3f air_spin %.4f "
                            "yaw %.4f" % (lv.rec.n - 1, st, s.inp[2], i32(s, 0x184c),
                                          i32(s, 0x1858), b(s, 0x1878), f32(s, 0x1854),
                                          f32(s, 0xdbc), common.yaw(s)))
                        if started is None and press_at is not None and n > press_at and (
                                b(s, 0x1878) or (i32(s, 0x184c), i32(s, 0x1858)) != cnt0):
                            started = (lv.rec.n - 1, st, i32(s, 0x184c), i32(s, 0x1858))
                    flown = flown or (md == 6 and common.airborne(s))
                    if (flown and (md != 6 or not common.airborne(s)) and n > a.jf + 3
                            and td is None):
                        td = n
                        log("  touchdown/exit rec %d: %#x/%d grade %d code %d" % (
                            lv.rec.n - 1, st, md, i32(s, 0xd9c), i32(s, 0xda0)))
                    if td is not None and n - td >= 40:
                        break
                    prev = s
                log("  RESULT %s: pressed %s, spin started %s" % (
                    name, "no" if press_at is None else "yes", started))
                res.append((name, press_at is not None, started))
    log("SUMMARY %s: records %d; trials %d, pressed %d, started %d" % (
        path, lv.rec.n, len(res), sum(1 for r in res if r[1]), sum(1 for r in res if r[2])))
finally:
    lv.close()
