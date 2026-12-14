"""Row 9 pier trials (LEVEL_BRANCHES.md 6.4, plan 11 B4): a feedback ride with a
per-frame CSV of the pier lists, the two nodes and the tail chain.

python3 pier.py --out DIR [--snap F.snap] [--frames N] [--x-min X] [--x-max X]
                [--z-target Z] [--stop-after-out K] [--hold-left-at X]

Read-only apart from the rig (fixed step, h pin, query tap) and the idle-timer
reset. Steering is coverage_real.FeedbackSteer with the given bounds.

CSV columns (one row per stepped frame):
  rec frame clock71c07c state mode x y z (P+8 node translation, +0x3c) yaw
  air (byte P+0x454) wiped (byte P+0xd74)
  a0 a1 a2 acnt (P+0x19d0..0x19dc) b0 b1 b2 bcnt (P+0x19e0..0x19ec): pointers are
    written as the pier piece's index in PIECES (printed in the header, "-" = 0,
    "?" + hex = not a piece)
  p8 pe1c pd28 (pointers P+8, P+0xe1c, P+0xd28, hex)
  m_x m_y m_z: *(P+0xe1c) +0x4c -> +0x30 (the model's world translation)
  d_x d_y d_z: *(P+0xd28) +0x4c -> +0x30 (6.1's model, M+0x9bc)
  b_x b_y b_z: the "BOARD" node of model *(P+0xe1c) (names at model+0x200,
    nodes model+0x1f0..0x1f4, as FUN_0056f750), node+0x4c -> +0x30
  b50_x b50_y b50_z: the same node's +0x50 matrix -> +0x30; p1dc (byte P+0x1dc)
  score (P+0x100c) chains (P+0x11cc) tail_n (tail chain K+0xc) tail (kind:id list
    of the tail chain, hex ids)
  bit9 hit19: per piece (PIECES order) bit 9 of obj+0x70 and byte entry+0x19
  w70: obj+0x70 of the first middle piece (hex)
"""
import argparse
import os
import struct
import sys

import common
import coverage_real
import snapshot
import tap_real


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    ap.add_argument("--snap", default=None)
    ap.add_argument("--frames", type=int, default=1500)
    ap.add_argument("--x-min", type=float, default=-45.0)
    ap.add_argument("--x-max", type=float, default=20.0)
    ap.add_argument("--z-target", type=float, default=5.8)
    ap.add_argument("--stop-after-out", type=int, default=0,
                    help="end this many frames after list B empties (0: run --frames)")
    ap.add_argument("--tag", default="pier")
    ap.add_argument("--dive-at", type=float, default=None,
                    help="once x < this, steer down the face: z_target -30, max tilt --dive-tilt")
    ap.add_argument("--dive-tilt", type=float, default=1.4)
    ap.add_argument("--paddle-tilt", type=float, default=None,
                    help="prone trial: never stand; in states 5/6 turn to heading -x tilted by this "
                         "(radians, + toward +z) and hold Up; from the next respawn on")
    ap.add_argument("--bit9", action="store_true",
                    help="LIVE WRITE: set bit 9 of obj+0x70 on every pier piece for the run "
                         "(restored at the end; a restart also undoes it)")
    a = ap.parse_args()
    os.makedirs(a.out, exist_ok=True)
    csvp = os.path.join(a.out, a.tag + ".csv")
    if os.path.exists(csvp):
        raise SystemExit("refusing to overwrite %s" % csvp)
    lv = common.Live(a.snap, notes="pier trial (plan 11 B4, LEVEL_BRANCHES 6.4). ")
    p = lv.rig.p
    u = p.u32
    f3 = lambda addr: struct.unpack("<3f", p.read(addr, 12))
    saved = []
    try:
        level = u(u(0x71BFF4) + 0x268)
        mgr = u(0x6E8D60)
        pieces = []                                  # (entry, obj, name, t)
        e, n = u(mgr + 0x29C), 0
        while e and n < 500:
            obj = u(e + 0x1C)
            if obj:
                name = p.read(u(obj + 0x7C), 40).split(b"\0")[0].decode("latin1")
                if "sebastian_pier" in name:
                    pieces.append((e, obj, name, f3(u(obj + 0x4C) + 0x30)))
            e, n = u(e + 4), n + 1
        idx = {obj: i for i, (_, obj, _, _) in enumerate(pieces)}
        mid = next((obj for _, obj, nm, _ in pieces if nm.endswith("middle")), 0)
        hdr = ["# level %d, %d pier pieces" % (level, len(pieces))]
        hdr += ["# piece %d %s obj %#x t %.2f %.2f %.2f" % (i, nm, obj, *t)
                for i, (_, obj, nm, t) in enumerate(pieces)]
        cols = ("rec frame clock state mode x y z yaw air wiped a0 a1 a2 acnt b0 b1 b2 bcnt "
                "p8 pe1c pd28 m_x m_y m_z d_x d_y d_z b_x b_y b_z b50_x b50_y b50_z p1dc "
                "score chains tail_n tail bit9 hit19 w70").split()
        out = open(csvp, "w")
        out.write("\n".join(hdr) + "\n" + ",".join(cols) + "\n")
        print("\n".join(hdr), flush=True)
        if a.bit9:
            for _, o, nm, _ in pieces:
                w = u(o + 0x70)
                saved.append((o, w))
                lv.write(o + 0x70, struct.pack("<I", w | 0x200))
            print("bit 9 set on %d pieces" % len(saved), flush=True)
        steer = coverage_real.FeedbackSteer(z_target=a.z_target, x_min=a.x_min, x_max=a.x_max)
        board = {}

        def ptr_name(v):
            return "-" if v == 0 else str(idx[v]) if v in idx else "?%x" % v

        def board_node(model):
            if model not in board:
                board[model] = None
                lo, hi, names = u(model + 0x1F0), u(model + 0x1F4), u(model + 0x200)
                for i in range((hi - lo) // 4 if 0 < hi - lo < 4096 else 0):
                    o = u(names + 8 * i + 4)
                    if o and p.read(u(o), 6) == b"BOARD\0":
                        board[model] = u(lo + 4 * i)
                        break
            return board[model]

        def tail():
            head = u(P + 0x11C8)
            if not head:
                return 0, ""
            last = u(head + 4)
            if not last or last == head:
                return 0, ""
            K = last + 8
            cnt = u(K + 0xC)
            L, ids, node, k = u(K + 8), [], None, 0
            if L:
                node = u(L)
                while node and node != L and k < 70:
                    ids.append("%d:%x" % (u(node + 8), u(node + 0xC)))
                    node, k = u(node), k + 1
            return cnt, " ".join(ids)

        import math
        rec, out_left = 0, None
        steer_keys = steer.keys
        if a.paddle_tilt is not None:
            want = math.atan2(math.sin(a.paddle_tilt), -math.cos(a.paddle_tilt))

            def steer_keys(st_):
                if st_.regions is None:
                    return []
                reg_ = coverage_real.regions_of(st_.regions)
                stv = coverage_real.state_of(reg_)
                if stv not in (5, 6):
                    return []
                err = (want - coverage_real.yaw(reg_) + math.pi) % (2 * math.pi) - math.pi
                if err > 0.1:
                    return ["Left"]
                if err < -0.1:
                    return ["Right"]
                return ["Up"]
        for i in range(a.frames):
            s = lv.step(steer_keys(lv.s), record=bool(a.snap))
            if s.regions is None:
                continue
            P = s.pl
            if a.dive_at is not None and steer.z_target != -30.0 and \
                    coverage_real.node_pos(coverage_real.regions_of(s.regions))[0] < a.dive_at:
                steer.z_target, steer.max_tilt = -30.0, a.dive_tilt
                print("dive at rec %d" % rec, flush=True)
            reg = coverage_real.regions_of(s.regions)
            x, y, z = coverage_real.node_pos(reg)
            pe1c, pd28, p8 = u(P + 0xE1C), u(P + 0xD28), u(P + 8)
            m = f3(u(pe1c + 0x4C) + 0x30) if pe1c else (0, 0, 0)
            d = f3(u(pd28 + 0x4C) + 0x30) if pd28 else (0, 0, 0)
            bn = board_node(pe1c) if pe1c else None
            b = f3(u(bn + 0x4C) + 0x30) if bn else (0, 0, 0)
            b50 = f3(u(bn + 0x50) + 0x30) if bn and u(bn + 0x50) else (0, 0, 0)
            la = [u(P + 0x19D0 + 4 * k) for k in range(4)]
            lb = [u(P + 0x19E0 + 4 * k) for k in range(4)]
            tn, tl = tail()
            row = [rec, s.frame, "%.3f" % struct.unpack("<f", p.read(0x71C07C, 4))[0],
                   "%x" % u(P + 0x2C), u(P + 0x34), "%.3f" % x, "%.3f" % y, "%.3f" % z,
                   "%.3f" % coverage_real.yaw(reg), p.u8(P + 0x454), p.u8(P + 0xD74)]
            row += [ptr_name(v) for v in la[:3]] + [la[3]] + [ptr_name(v) for v in lb[:3]] + [lb[3]]
            row += ["%x" % p8, "%x" % pe1c, "%x" % pd28]
            row += ["%.3f" % v for v in m + d + b + b50] + [p.u8(P + 0x1DC)]
            row += [u(P + 0x100C), u(P + 0x11CC), tn, tl]
            row += ["".join(str((u(o + 0x70) >> 9) & 1) for _, o, _, _ in pieces),
                    "".join(str(p.u8(en + 0x19)) for en, _, _, _ in pieces),
                    "%x" % (u(mid + 0x70) if mid else 0)]
            out.write(",".join(str(v) for v in row) + "\n")
            rec += 1
            if rec % 100 == 0:
                out.flush()
                print("rec %d st %x x %.1f z %.1f air %d A %s B %s score %d" % (
                    rec, u(P + 0x2C), x, z, p.u8(P + 0x454), la[3], lb[3], u(P + 0x100C)), flush=True)
            if a.stop_after_out:
                if lb[3] > 0:
                    out_left = a.stop_after_out
                elif out_left is not None:
                    out_left -= 1
                    if out_left <= 0:
                        break
        out.close()
        print("rows", rec, "->", csvp, flush=True)
    finally:
        for o, w in saved:
            lv.write(o + 0x70, struct.pack("<I", w))
        if saved:
            print("bit 9 restored", flush=True)
        lv.close()


if __name__ == "__main__":
    main()
