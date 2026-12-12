"""Hold the pause menu open and sample drive_real.pause_row on each row (live check).

python3 pausecheck.py --out DIR [--n 40 --secs 5]

Opens the pause menu (Escape) if it is not open, then for rows 0..5 (Down from
CONTINUE; J is never pressed) takes N single-grab readings over SECS seconds and
the steady reading; saves one grab per row. Ends with Up back to CONTINUE (re-read
after each tap) and Escape (play resumes); if the menu cannot be read on the way
back, no further key is sent and it is left as it is. Writes DIR/pause_rows.csv and
DIR/row<k>.png.
"""
import argparse, os, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import drive_real as d

ap = argparse.ArgumentParser()
ap.add_argument("--out", required=True)
ap.add_argument("--n", type=int, default=40)
ap.add_argument("--secs", type=float, default=5.0)
a = ap.parse_args()
import lease
lease.guard("pausecheck")
os.makedirs(a.out, exist_ok=True)
csv = os.path.join(a.out, "pause_rows.csv")
if os.path.exists(csv):
    sys.exit("refusing to overwrite " + csv)
disp = d.Display()
inj = d.Injector(disp, "sendevent")
hold = 0.3
for _ in range(4):                       # Escape is dropped at times (e.g. in a wipe-out)
    if d.pause_row(disp) is not None:
        break
    inj.tap("Escape", hold)
    d.wait_until(lambda: d.pause_row(disp) is not None, 4.0, poll=0.3)
time.sleep(1.0)
row0 = d.pause_row_steady(lambda: d.pause_row(disp))
print("open, steady row", row0, flush=True)
if row0 != 0:
    print("not on CONTINUE; stopping (menu left as is)")
    sys.exit(1)
lines = ["expect,i,t,row"]
summary = []
for k in range(6):
    if k:
        for attempt in range(3):          # the menu drops taps: re-tap until the row moves
            inj.tap("Down", hold)
            time.sleep(1.0)
            now = d.pause_row_steady(lambda: d.pause_row(disp))
            print("  Down (try %d): steady row %s" % (attempt + 1, now), flush=True)
            if now != k - 1:
                break
    t0 = time.time()
    got = []
    for i in range(a.n):
        r = d.pause_row(disp)
        got.append(r)
        lines.append("%d,%d,%.3f,%s" % (k, i, time.time() - t0, "" if r is None else r))
        time.sleep(max(0.0, a.secs / a.n - 0.35))  # one grab takes ~0.35 s
    st = d.pause_row_steady(lambda: d.pause_row(disp))
    rgb, w, h = disp.grab_rgb(disp.find(d.DESKTOP))
    d.write_png(os.path.join(a.out, "row%d.png" % k), rgb, w, h)
    hit = sum(1 for r in got if r == k)
    none = sum(1 for r in got if r is None)
    wrong = len(got) - hit - none
    # longest None streak in samples
    s = m = 0
    for r in got:
        s = s + 1 if r is None else 0
        m = max(m, s)
    summary.append((k, hit, none, wrong, m, st))
    print("row %d %-14s hit %d/%d none %d wrong %d max-none-streak %d steady %s (%.1fs)"
          % (k, d.PAUSE_ROWS[k], hit, len(got), none, wrong, m, st, time.time() - t0), flush=True)
    if st != k:
        print("steady read disagrees (wanted %d, read %s); sampling stops here" % (k, st))
        break
open(csv, "w").write("\n".join(lines) + "\n")
# back to CONTINUE, then close
for _ in range(10):
    r = d.pause_row_steady(lambda: d.pause_row(disp))
    if r == 0 or r is None:           # unread: no blind Up
        break
    inj.tap("Up", hold)
    time.sleep(1.0)
else:
    r = d.pause_row_steady(lambda: d.pause_row(disp))
if r is None:
    print("pause menu not read; no further key sent, menu left as it is", flush=True)
elif r != 0:
    print("still on row %d after 10 Up; no Escape sent, menu left open" % r, flush=True)
if r == 0:
    print("back on CONTINUE", flush=True)
    inj.tap("Escape", hold)
    time.sleep(1.5)
    print("Escape sent; pause_row now", d.pause_row(disp), flush=True)
