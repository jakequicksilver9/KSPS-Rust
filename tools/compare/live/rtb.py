"""Pause menu -> RETURN TO BOAT -> YES, every move checked on screen (live batch 2).

python3 rtb.py   (needs KSPS_LEASE_OWNER). Escape until the pause menu reads, Up from
CONTINUE (wraps to RETURN TO BOAT, re-read after each tap), J, Up (YES), J, then waits
for the boat's FREESURF panel. Ends with an error, and Escape, if a row cannot be read.
"""
import os, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import drive_real as d
import lease
lease.guard("rtb")
disp = d.Display()
inj = d.Injector(disp, "sendevent")
hold = 0.3
read = lambda: d.pause_row_steady(lambda: d.pause_row(disp))
for _ in range(4):
    if d.pause_row(disp) is not None:
        break
    inj.tap("Escape", hold)
    d.wait_until(lambda: d.pause_row(disp) is not None, 4.0, poll=0.3)
time.sleep(1.0)
row = read()
print("pause row", row, flush=True)
if row is None:
    sys.exit("pause menu not read")
for _ in range(10):
    if row == 5:
        break
    inj.tap("Up", hold)
    time.sleep(1.0)
    row = read()
    print("  row", row, flush=True)
    if row is None:
        inj.tap("Escape", hold)
        sys.exit("highlight lost; Escape sent")
if read() != 5:
    inj.tap("Escape", hold)
    sys.exit("not on RETURN TO BOAT; Escape sent")
inj.tap("j", hold)
time.sleep(1.5)
inj.tap("Up", hold)
time.sleep(1.0)
inj.tap("j", hold)
ok = d.wait_until(lambda: d.boat_menu(disp) == "freesurf", 60, poll=1.0)
print("boat FREESURF" if ok else "boat panel not read within 60 s", flush=True)
sys.exit(0 if ok else 1)
