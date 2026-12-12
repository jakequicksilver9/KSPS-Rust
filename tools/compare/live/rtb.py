"""Pause menu -> RETURN TO BOAT -> YES (live batch 2).

python3 rtb.py   (needs KSPS_LEASE_OWNER). Escape until the pause menu reads, Up from
CONTINUE (wraps to RETURN TO BOAT, re-read after each tap), J, Up (YES), J, then waits
for the boat's FREESURF panel.

What is read on screen: the pause row before and after every Up, once more before the
first J, and after that J that the pause rows are gone (pause_row None twice running).
What is not: the YES/NO dialog itself has no reader, so the Up to YES and the last J
are sent unread; only the boat's FREESURF panel afterwards says they took.

Ends with an error, and Escape, if a pause row cannot be read. If the pause rows still
read after the first J (J dropped, or something else on screen) it ends with an error
and sends no further key. That check has not run against the game yet: if the dialog
itself should read as a pause row, the script stops there with the dialog left open.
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
after = [d.pause_row(disp), d.pause_row(disp)]
print("after J: pause row reads", after, flush=True)
if after != [None, None]:
    sys.exit("pause rows still read after J on RETURN TO BOAT; no further key sent")
inj.tap("Up", hold)
time.sleep(1.0)
inj.tap("j", hold)
ok = d.wait_until(lambda: d.boat_menu(disp) == "freesurf", 60, poll=1.0)
print("boat FREESURF" if ok else "boat panel not read within 60 s", flush=True)
sys.exit(0 if ok else 1)
