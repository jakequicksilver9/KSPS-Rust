"""Grab the real game and the rebuild on one clock.

    python tools/compare/capture.py --run bells-demo --interval 0.1 --duration 5

Writes captures/compare/<run>/real/NNNNN.png and .../ours/NNNNN.png (same
index = same tick), plus frames.csv (when each grab happened, on the Windows
clock, seconds from tick 0) and meta.json. Run launch.py first.

Where the real game's pixels come from (--real-source):

  x11 (default)  Read straight out of the X server inside WSL by xgrab.py.
                 This is the only way to see the game at its real frame rate:
                 the WSLg window on the Windows desktop repaints ~3 times a
                 second ("[WARN:COPY MODE]" in its title) while the game draws
                 ~30. Both sides tick on wall-clock time; the WSL-to-Windows
                 clock offset is measured first and recorded in meta.json.
  window         Grab the WSLg window on the Windows desktop, same as ours.
                 Same instant for both sides (one screen copy), but the real
                 side will mostly repeat frames.

How the rebuild (and the real game with --real-source window) is grabbed
(--method):

  screen (default)  copy the screen region; the windows are pinned topmost
                    for the run. With --real-source window, one copy covers
                    both pictures, so the two sides are literally the same
                    instant.
  print             PrintWindow: works when covered, but ~90 ms per grab of
                    the Bevy window, so it limits the tick rate.

PNG encoding happens on worker threads. A tick that cannot be met is taken
late rather than skipped; late_ms in frames.csv says by how much.
"""

import argparse
import concurrent.futures as cf
import datetime
import json
import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import wincap  # noqa: E402

REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
DISTRO = "Ubuntu"
WSL_TOOLS = "/mnt/c/Projs/KSPS/tools/compare"


def wsl_path(p):
    p = os.path.abspath(p).replace("\\", "/")
    return "/mnt/" + p[0].lower() + p[2:]


def clock_offset(pings=7):
    """WSL wall clock minus Windows wall clock, from the tightest of a few
    round trips over a pipe. Returns (offset_s, rtt_s)."""
    p = subprocess.Popen(["wsl.exe", "-d", DISTRO, "--", "python3", "-u", "-c",
                          "import sys,time\nfor _ in sys.stdin: print(repr(time.time()), flush=True)"],
                         stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    best = None
    for _ in range(pings):
        t0 = time.time()
        p.stdin.write("x\n")
        p.stdin.flush()
        tw = float(p.stdout.readline())
        t1 = time.time()
        if best is None or t1 - t0 < best[1]:
            best = (tw - (t0 + t1) / 2, t1 - t0)
    p.stdin.close()
    p.wait()
    return best


def screen_pair(rt, ot):
    """One screen copy of the box around both pictures -> (rgb_real, rgb_ours)."""
    rx, ry, _, _ = rt.screen_rect()
    ox, oy, _, _ = ot.screen_rect()
    bx, by = min(rx, ox), min(ry, oy)
    bw = max(rx + rt.w, ox + ot.w) - bx
    bh = max(ry + rt.h, oy + ot.h) - by
    g = wincap.Grabber(bw, bh)
    s = bw * 4

    def crop(raw, x, y, w, h):
        rows = b"".join(raw[(y + r) * s + x * 4:(y + r) * s + (x + w) * 4] for r in range(h))
        return wincap.bgra_to_rgb(rows, w, h)

    def grab():
        raw = g.screen_region(bx, by)
        return crop(raw, rx - bx, ry - by, rt.w, rt.h), crop(raw, ox - bx, oy - by, ot.w, ot.h)
    return grab


class Tally:
    def __init__(self):
        self.prev, self.stale, self.blank = None, 0, 0

    def add(self, img):
        if img == self.prev:
            self.stale += 1
        if wincap.is_blank(img):
            self.blank += 1
        self.prev = img

    def say(self, side, n):
        note = []
        if self.stale:
            note.append(f"{self.stale}/{n} unchanged from the previous tick")
        if self.blank:
            note.append(f"{self.blank}/{n} all-black")
        print(f"{side}: " + ("; ".join(note) if note else "every frame changed and had content"))


def start_xgrab(out, interval, ticks):
    """Start xgrab.py in WSL and wait until it has the window and is ready."""
    cmd = ["wsl.exe", "-d", DISTRO, "--", "env", "DISPLAY=:0", "python3", "-u", f"{WSL_TOOLS}/xgrab.py",
           "--out", wsl_path(os.path.join(out, "real")),
           "--interval", str(interval), "--count", str(ticks)]
    p = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    line = p.stdout.readline().strip()
    if line != "READY":
        p.kill()
        sys.exit(f"xgrab did not start: {line!r} {p.stderr.read().strip()}")
    return p


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--run", default=None, help="run name (default: timestamp)")
    ap.add_argument("--interval", type=float, default=0.1, help="seconds between ticks (default 0.1)")
    ap.add_argument("--duration", type=float, default=5.0, help="seconds to capture (default 5)")
    ap.add_argument("--real-source", choices=("x11", "window"), default="x11")
    ap.add_argument("--method", choices=("screen", "print"), default="screen")
    ap.add_argument("--level", type=int, default=1, help="zlib level for the PNGs (default 1, fast)")
    a = ap.parse_args()

    run = a.run or datetime.datetime.now().strftime("%Y%m%d-%H%M%S")
    out = os.path.join(REPO, "captures", "compare", run)
    for side in ("real", "ours"):
        os.makedirs(os.path.join(out, side), exist_ok=True)

    real = wincap.find(wincap.REAL_TITLE)
    ours = wincap.find(wincap.OURS_TITLE)
    if not ours or (a.real_source == "window" and not real):
        sys.exit(f"missing window(s): real={'ok' if real else 'none'} ours={'ok' if ours else 'none'}"
                 " -- run tools/compare/launch.py first")
    wincap.square_corners(ours)
    ot = wincap.ours_target(ours, a.method)
    rt = wincap.real_target(real, a.method) if a.real_source == "window" else None
    if rt and (rt.w, rt.h) != (ot.w, ot.h):
        print(f"warning: sizes differ, real {rt.w}x{rt.h} vs ours {ot.w}x{ot.h}")

    ticks = max(1, int(round(a.duration / a.interval)))
    offset = rtt = None
    xg = None
    if a.real_source == "x11":
        offset, rtt = clock_offset()
        print(f"WSL clock offset {offset * 1000:+.1f} ms (round trip {rtt * 1000:.1f} ms)")
        xg = start_xgrab(out, a.interval, ticks)
    start = time.time() + 1.0  # lead time so the first ticks are not late
    if xg:
        xg.stdin.write(f"{start + offset:.4f}\n")
        xg.stdin.flush()

    pinned = [h for h in ((real if rt else None), ours) if h and a.method == "screen"]
    for h in pinned:
        wincap.set_topmost(h, True)
    both = screen_pair(rt, ot) if rt and a.method == "screen" else None

    pool = cf.ThreadPoolExecutor(max_workers=max(2, (os.cpu_count() or 4) // 2))
    futures, rows = [], []
    tally = {"real": Tally(), "ours": Tally()}
    print(f"capturing {ticks} ticks every {a.interval}s into {out}")
    try:
        for i in range(ticks):
            due = start + i * a.interval
            now = time.time()
            if due > now:
                time.sleep(due - now)
            t = time.time()
            if both:
                img_r, img_o = both()
                tr = t
            elif rt:
                img_r = rt.grab()
                tr, t = t, time.time()
                img_o = ot.grab()
            else:
                img_r, tr = None, None
                img_o = ot.grab()
            rows.append([i, tr, t, max(0.0, (min(t, tr or t) - due) * 1000)])
            tally["ours"].add(img_o)
            futures.append(pool.submit(wincap.write_png, os.path.join(out, "ours", f"{i:05d}.png"),
                                       img_o, ot.w, ot.h, a.level))
            if img_r is not None:
                tally["real"].add(img_r)
                futures.append(pool.submit(wincap.write_png, os.path.join(out, "real", f"{i:05d}.png"),
                                           img_r, rt.w, rt.h, a.level))
    finally:
        for h in pinned:
            wincap.set_topmost(h, False)
        for f in futures:
            f.result()
        pool.shutdown()
        ot.close()
        if rt:
            rt.close()

    if xg:
        tw = time.time()
        print("waiting for xgrab to hand over the real frames...")
        try:
            so, se = xg.communicate(timeout=300 + a.duration)
        except subprocess.TimeoutExpired:
            xg.kill()
            so, se = xg.communicate()
            print("xgrab timed out; whatever frames it delivered are kept")
        print(f"xgrab finished {time.time() - tw:.1f}s after the last tick")
        if xg.returncode:
            print(f"xgrab failed ({xg.returncode}): {se.strip()}")
        xt, xms = {}, []
        for line in so.splitlines():
            k, v, ms = line.split(",")
            xt[int(k)] = float(v) - offset  # onto the Windows clock
            xms.append(float(ms))
        if xms:
            print(f"X grabs: median {sorted(xms)[len(xms) // 2]:.0f} ms, worst {max(xms):.0f} ms")
        for r in rows:
            r[1] = xt.get(r[0])
        for r in rows:
            p = os.path.join(out, "real", f"{r[0]:05d}.png")
            if os.path.exists(p):
                tally["real"].add(wincap.read_png(p)[0])

    with open(os.path.join(out, "frames.csv"), "w", newline="") as f:
        f.write("index,t_real,t_ours,skew_ms,late_ms\n")
        for i, tr, to, late in rows:
            skew = "" if tr is None else f"{(to - tr) * 1000:.2f}"
            trs = "" if tr is None else f"{tr - start:.4f}"
            f.write(f"{i},{trs},{to - start:.4f},{skew},{late:.2f}\n")
    meta = {
        "run": run,
        "captured": datetime.datetime.now().isoformat(timespec="seconds"),
        "interval": a.interval, "duration": a.duration, "frames": len(rows),
        "method": a.method, "real_source": a.real_source,
        "wsl_clock_offset_ms": None if offset is None else round(offset * 1000, 2),
        "wsl_clock_rtt_ms": None if rtt is None else round(rtt * 1000, 2),
        "real": {"title": wincap.window_text(real) if real else None},
        "ours": {"title": wincap.window_text(ours), "size": [ot.w, ot.h]},
    }
    with open(os.path.join(out, "meta.json"), "w") as f:
        json.dump(meta, f, indent=2)

    skews = [(to - tr) * 1000 for _, tr, to, _ in rows if tr is not None]
    late = [r[3] for r in rows]
    print(f"done: {len(rows)} ticks; late max {max(late):.1f} ms"
          + (f"; real-vs-ours skew mean {sum(skews) / len(skews):+.1f} ms, worst "
             f"{max(skews, key=abs):+.1f} ms" if skews else "; no real timestamps"))
    tally["real"].say("real", len(rows))
    tally["ours"].say("ours", len(rows))
    print(f"next: python tools/compare/compose.py {run}")


if __name__ == "__main__":
    main()
